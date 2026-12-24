-- Names found in documents without a model, records nobody has confirmed yet, and what each link
-- was based on.

ALTER TABLE parties
    -- Made for a name in the documents; on no list until somebody confirms it.
    ADD COLUMN tentative BOOLEAN NOT NULL DEFAULT FALSE,
    -- The record of the user.
    ADD COLUMN is_self BOOLEAN NOT NULL DEFAULT FALSE,
    -- Left out of every diagram.
    ADD COLUMN off_diagram BOOLEAN NOT NULL DEFAULT FALSE,
    ADD CONSTRAINT parties_tentative_alone CHECK (NOT tentative OR (merged_into IS NULL AND NOT is_self));
CREATE UNIQUE INDEX idx_parties_self ON parties(user_id) WHERE is_self;
CREATE UNIQUE INDEX idx_parties_tentative ON parties(user_id, kind, norm) WHERE tentative;
CREATE INDEX idx_parties_confirmed ON parties(user_id) WHERE NOT tentative;

ALTER TABLE document_entities
    -- What each source says of the name: 'ai', 'rule' (its form and surroundings), 'known' (it is
    -- the name of a record). The name goes when no source has it any more.
    ADD COLUMN found JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN quote TEXT,
    -- Where it stands in the text, in UTF-16 units.
    ADD COLUMN text_start INT,
    ADD COLUMN text_end INT,
    -- What gave it its record: 'number', 'decided' (by the user), 'name' or 'likely'.
    ADD COLUMN settled_by VARCHAR(10),
    -- How likely the likeliest record is, as log2 of the odds, and what spoke for and against it.
    ADD COLUMN bits REAL,
    ADD COLUMN why JSONB,
    -- Worth asking the user about.
    ADD COLUMN ask BOOLEAN NOT NULL DEFAULT FALSE;
UPDATE document_entities
SET found = jsonb_build_object('ai', jsonb_strip_nulls(jsonb_build_object('role', role, 'number', number)));

ALTER TABLE party_facts
    -- The rule that read it.
    ADD COLUMN rule_key VARCHAR(40),
    -- Where the quote stands in the text, in UTF-16 units.
    ADD COLUMN quote_start INT,
    ADD COLUMN quote_end INT,
    DROP CONSTRAINT IF EXISTS party_facts_origin_check,
    ADD CONSTRAINT party_facts_origin_check CHECK (origin IN ('user', 'ai', 'import', 'rule'));
CREATE INDEX idx_party_facts_rule ON party_facts(user_id, rule_key) WHERE rule_key IS NOT NULL;

-- What was read from each document's text, and whether it has to be read or settled again.
CREATE TABLE document_readings (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- 'read': the text; 'settle': only which record each name is.
    due VARCHAR(6) CHECK (due IN ('read', 'settle')),
    due_since TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    attempts INT NOT NULL DEFAULT 0,
    -- The rules it was read with; newer ones read it again.
    version INT NOT NULL DEFAULT 0,
    paper_number TEXT,
    paper_day DATE
);
CREATE INDEX idx_document_readings_due ON document_readings(due_since) WHERE due IS NOT NULL;
CREATE INDEX idx_document_readings_user ON document_readings(user_id);
INSERT INTO document_readings (document_id, user_id, due, due_since)
SELECT id, user_id, 'read', created_at FROM documents
WHERE user_id IS NOT NULL AND COALESCE(NULLIF(ocr_text, ''), content, '') <> '';

CREATE FUNCTION document_text_changed() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO document_readings (document_id, user_id, due)
    VALUES (NEW.id, NEW.user_id, 'read')
    ON CONFLICT (document_id) DO UPDATE SET due = 'read', due_since = NOW(), attempts = 0;
    RETURN NULL;
END
$$;
CREATE TRIGGER document_text_added AFTER INSERT ON documents FOR EACH ROW
    WHEN (NEW.user_id IS NOT NULL AND COALESCE(NULLIF(NEW.ocr_text, ''), NEW.content, '') <> '')
    EXECUTE FUNCTION document_text_changed();
CREATE TRIGGER document_text_changed AFTER UPDATE OF ocr_text, content ON documents FOR EACH ROW
    WHEN (NEW.user_id IS NOT NULL AND COALESCE(NULLIF(NEW.ocr_text, ''), NEW.content, '')
          IS DISTINCT FROM COALESCE(NULLIF(OLD.ocr_text, ''), OLD.content, ''))
    EXECUTE FUNCTION document_text_changed();

-- Names of records the archive was already searched for.
CREATE TABLE linking_names (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind VARCHAR(20) NOT NULL,
    norm TEXT NOT NULL,
    PRIMARY KEY (user_id, kind, norm)
);

-- Every document is about to be read with these.
INSERT INTO linking_names (user_id, kind, norm) SELECT DISTINCT user_id, kind, norm FROM party_known_names;

-- Absent means on.
CREATE TABLE linking_settings (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    enabled BOOLEAN NOT NULL DEFAULT TRUE
);

-- What the user said about who a name is, with the clues there were, to weigh them better.
CREATE TABLE match_decisions (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    kind VARCHAR(20) NOT NULL,
    norm TEXT NOT NULL,
    party_id UUID NOT NULL REFERENCES parties(id) ON DELETE CASCADE,
    same BOOLEAN NOT NULL,
    clues JSONB NOT NULL,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (document_id, kind, norm, party_id)
);
CREATE INDEX idx_match_decisions_user ON match_decisions(user_id);

-- The names records are known by: not those only found in documents.
CREATE OR REPLACE VIEW party_known_names AS
    SELECT p.user_id, p.kind, COALESCE(p.merged_into, p.id) AS party_id, p.name, p.norm FROM parties p
    WHERE NOT p.tentative
    UNION
    SELECT p.user_id, p.kind, COALESCE(p.merged_into, p.id), f.value, f.norm
    FROM party_facts f JOIN parties p ON p.id = f.party_id
    WHERE f.status = 'accepted' AND f.field LIKE 'name.%' AND f.norm <> ''
      AND f.field NOT IN ('name.family', 'name.middle', 'name.given', 'name.preferred', 'name.prefix',
                          'name.nickname');

-- A tentative record that something is recorded about, or that is linked by hand or to a face, is
-- a record like any other: nothing outside linking has to know about tentative ones.
CREATE FUNCTION confirm_party_in_use() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    UPDATE parties SET tentative = FALSE, updated_at = NOW() WHERE id = NEW.party_id AND tentative;
    RETURN NEW;
END
$$;
CREATE TRIGGER confirm_linked_party BEFORE INSERT ON document_parties
    FOR EACH ROW EXECUTE FUNCTION confirm_party_in_use();
CREATE TRIGGER confirm_pictured_party BEFORE INSERT OR UPDATE OF party_id ON face_groups
    FOR EACH ROW WHEN (NEW.party_id IS NOT NULL) EXECUTE FUNCTION confirm_party_in_use();
CREATE FUNCTION confirm_party_with_facts() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    UPDATE parties SET tentative = FALSE, updated_at = NOW()
    WHERE id IN (NEW.party_id, NEW.related_party_id) AND tentative;
    RETURN NEW;
END
$$;
CREATE TRIGGER confirm_party_with_facts BEFORE INSERT OR UPDATE OF party_id, related_party_id, status ON party_facts
    FOR EACH ROW WHEN (NEW.party_id IS NOT NULL OR NEW.related_party_id IS NOT NULL)
    EXECUTE FUNCTION confirm_party_with_facts();

-- Whoever is confirmed is meant wherever the name stands. When another record goes by the name
-- too, only the papers of this one are linked, by hand.
CREATE FUNCTION party_confirmed() RETURNS TRIGGER LANGUAGE plpgsql AS $$
DECLARE
    record UUID := COALESCE(NEW.merged_into, NEW.id);
    entity RECORD;
BEGIN
    FOR entity IN SELECT DISTINCT kind, norm FROM document_entities WHERE party_id = NEW.id LOOP
        IF EXISTS (SELECT 1 FROM party_known_names n
                   WHERE n.user_id = NEW.user_id AND n.kind = entity.kind AND n.norm = entity.norm
                     AND n.party_id <> record)
           OR EXISTS (SELECT 1 FROM party_name_rules r JOIN parties p ON p.id = r.party_id
                      WHERE r.user_id = NEW.user_id AND r.kind = entity.kind AND r.norm = entity.norm
                        AND COALESCE(p.merged_into, p.id) <> record) THEN
            INSERT INTO document_parties (document_id, party_id, user_id, roles, printed_name, origin)
            SELECT e.document_id, NEW.id, NEW.user_id, array_remove(ARRAY[e.role::text], NULL), e.name, 'user'
            FROM document_entities e
            WHERE e.party_id = NEW.id AND e.kind = entity.kind AND e.norm = entity.norm
            ON CONFLICT DO NOTHING;
        ELSE
            INSERT INTO party_name_rules (user_id, kind, norm, party_id)
            VALUES (NEW.user_id, entity.kind, entity.norm, NEW.id)
            ON CONFLICT (user_id, kind, norm) DO UPDATE SET party_id = EXCLUDED.party_id;
        END IF;
    END LOOP;
    UPDATE document_readings SET due = COALESCE(due, 'settle'), due_since = NOW(), attempts = 0
    WHERE document_id IN (SELECT document_id FROM document_entities WHERE party_id = NEW.id);
    RETURN NULL;
END
$$;
CREATE TRIGGER party_confirmed AFTER UPDATE OF tentative ON parties
    FOR EACH ROW WHEN (OLD.tentative AND NOT NEW.tentative) EXECUTE FUNCTION party_confirmed();

-- What is left of a deleted record is its name in the documents.
CREATE FUNCTION party_deleted() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    UPDATE document_readings SET due = COALESCE(due, 'settle'), due_since = NOW(), attempts = 0
    WHERE document_id IN (SELECT document_id FROM document_entities WHERE party_id = OLD.id);
    RETURN OLD;
END
$$;
CREATE TRIGGER party_deleted BEFORE DELETE ON parties
    FOR EACH ROW EXECUTE FUNCTION party_deleted();

-- One form for each statement, whichever of the two it is recorded with.
CREATE FUNCTION stated_as(field TEXT, subject TEXT, object TEXT) RETURNS TEXT
    LANGUAGE sql IMMUTABLE PARALLEL SAFE AS $$
    SELECT CASE
        WHEN field IN ('rel.spouse', 'rel.sibling', 'rel.partner', 'rel.friend', 'rel.colleague')
            THEN field || ' ' || LEAST(subject, object) || ' | ' || GREATEST(subject, object)
        WHEN field IN ('rel.father', 'rel.mother') THEN 'rel.child ' || object || ' | ' || subject
        WHEN field IN ('role.position', 'role.head', 'role.authorized')
            THEN 'employment.org ' || object || ' | ' || subject
        ELSE field || ' ' || subject || ' | ' || object
    END
$$;
