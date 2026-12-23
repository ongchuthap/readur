-- People and organisations. A record is a name plus facts: each fact says one thing about one
-- party, when it held, and which document says so. Which facts exist is described by
-- src/parties/catalogue.json, not by columns.
CREATE TABLE IF NOT EXISTS parties (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind VARCHAR(20) NOT NULL CHECK (kind IN ('person', 'organization')),
    name TEXT NOT NULL,
    -- Lower-cased and unaccented, like document_entities.norm.
    norm TEXT NOT NULL,
    -- Set when the record was merged into another. Its facts and links stay its own and are read
    -- through the other record, so separating them again loses nothing. Never points to a record
    -- that is itself merged.
    merged_into UUID REFERENCES parties(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT parties_not_into_itself CHECK (merged_into IS DISTINCT FROM id)
);
CREATE INDEX IF NOT EXISTS idx_parties_name ON parties(user_id, kind, norm);
CREATE INDEX IF NOT EXISTS idx_parties_merged ON parties(merged_into) WHERE merged_into IS NOT NULL;

CREATE TABLE IF NOT EXISTS party_facts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Null only for a proposal about a name that has no record yet (subject_*).
    party_id UUID REFERENCES parties(id) ON DELETE CASCADE,
    subject_kind VARCHAR(20),
    subject_name TEXT,
    subject_norm TEXT,
    -- A key of the catalogue; `label` names a custom one.
    field VARCHAR(60) NOT NULL,
    label TEXT,
    value TEXT NOT NULL DEFAULT '',
    -- What the value is compared by: digits of a phone number, characters of an identifier,
    -- otherwise the lower-cased, unaccented value.
    norm TEXT NOT NULL DEFAULT '',
    -- The other party of a relation.
    related_party_id UUID REFERENCES parties(id) ON DELETE CASCADE,
    -- Dates as written, and the range of days they can mean ("about 1948").
    start_text TEXT,
    start_min DATE,
    start_max DATE,
    end_text TEXT,
    end_min DATE,
    end_max DATE,
    place TEXT,
    number TEXT,
    issuer TEXT,
    note TEXT,
    -- The document that says so, and its words.
    document_id UUID REFERENCES documents(id) ON DELETE SET NULL,
    quote TEXT,
    origin VARCHAR(10) NOT NULL DEFAULT 'user' CHECK (origin IN ('user', 'ai', 'import')),
    -- A rejected proposal is kept so analysis does not make it again.
    status VARCHAR(10) NOT NULL DEFAULT 'accepted' CHECK (status IN ('accepted', 'proposed', 'rejected')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT party_facts_has_subject CHECK (
        party_id IS NOT NULL OR (status <> 'accepted' AND subject_norm IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS idx_party_facts_party ON party_facts(party_id);
CREATE INDEX IF NOT EXISTS idx_party_facts_related ON party_facts(related_party_id) WHERE related_party_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_party_facts_document ON party_facts(document_id) WHERE document_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_party_facts_user ON party_facts(user_id, status, field);

-- Who a document concerns, and as what.
CREATE TABLE IF NOT EXISTS document_parties (
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    party_id UUID NOT NULL REFERENCES parties(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    roles TEXT[] NOT NULL DEFAULT '{}',
    -- The name as the document prints it.
    printed_name TEXT,
    origin VARCHAR(10) NOT NULL DEFAULT 'user' CHECK (origin IN ('user', 'auto')),
    -- Why an automatic link was made.
    reason TEXT,
    -- A removed automatic link stays, so analysis does not make it again.
    dismissed BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (document_id, party_id)
);
CREATE INDEX IF NOT EXISTS idx_document_parties_party ON document_parties(party_id);

-- What to do with a name found in documents, decided once by the user: always link it to a
-- record, or (no record) never ask about it.
CREATE TABLE IF NOT EXISTS party_name_rules (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind VARCHAR(20) NOT NULL,
    norm TEXT NOT NULL,
    party_id UUID REFERENCES parties(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, kind, norm)
);

-- Pairs of records that look alike and are not the same.
CREATE TABLE IF NOT EXISTS party_distinct_pairs (
    low_id UUID NOT NULL REFERENCES parties(id) ON DELETE CASCADE,
    high_id UUID NOT NULL REFERENCES parties(id) ON DELETE CASCADE,
    PRIMARY KEY (low_id, high_id),
    CONSTRAINT party_distinct_pairs_ordered CHECK (low_id < high_id)
);

-- Every name a record goes by. `party_id` is the record it is read through.
CREATE OR REPLACE VIEW party_known_names AS
    SELECT p.user_id, p.kind, COALESCE(p.merged_into, p.id) AS party_id, p.name, p.norm FROM parties p
    UNION
    SELECT p.user_id, p.kind, COALESCE(p.merged_into, p.id), f.value, f.norm
    FROM party_facts f JOIN parties p ON p.id = f.party_id
    WHERE f.status = 'accepted' AND f.field LIKE 'name.%' AND f.norm <> ''
      AND f.field NOT IN ('name.family', 'name.middle', 'name.given', 'name.preferred', 'name.prefix',
                          'name.nickname');

-- What the document says about each name: its role, and the number printed with it. party_id is
-- the record the name was settled on; a person or organisation without one awaits a decision.
ALTER TABLE document_entities ADD COLUMN IF NOT EXISTS role VARCHAR(30);
ALTER TABLE document_entities ADD COLUMN IF NOT EXISTS number TEXT;
ALTER TABLE document_entities ADD COLUMN IF NOT EXISTS party_id UUID REFERENCES parties(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS idx_document_entities_party ON document_entities(party_id) WHERE party_id IS NOT NULL;
