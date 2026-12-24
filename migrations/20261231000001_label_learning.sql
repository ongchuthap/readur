-- Who gave a document a label. The model that learns labels learns only from those the user gave
-- or confirmed, or it would learn from itself.
ALTER TABLE document_labels
    ADD COLUMN IF NOT EXISTS origin TEXT NOT NULL DEFAULT 'user'
        CHECK (origin IN ('user', 'source', 'ai', 'model', 'rule')),
    -- The words of the document that spoke most for a label the model gave.
    ADD COLUMN because TEXT[];

-- Analysis did not say so until now. A label it named may have been given by hand all the same;
-- taking that for the user's word is the worse mistake.
UPDATE document_labels dl SET origin = 'ai'
FROM labels l, document_profiles p
WHERE l.id = dl.label_id AND p.document_id = dl.document_id
  AND jsonb_typeof(p.ai_output->'tags') = 'array'
  AND EXISTS (SELECT 1 FROM jsonb_array_elements_text(p.ai_output->'tags') AS tag
              WHERE LOWER(btrim(regexp_replace(translate(tag, '#,', '  '), '\s+', ' ', 'g'))) = LOWER(l.name));

-- What was learned from one user's labels. No row means nothing yet, with suggestions on.
CREATE TABLE label_learning (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    mode TEXT NOT NULL DEFAULT 'suggest' CHECK (mode IN ('off', 'suggest', 'apply')),
    -- The weights, in the versioned form of src/learning/model.rs.
    model BYTEA,
    -- How each label did when the model was tested on documents it had not seen.
    report JSONB,
    documents INT NOT NULL DEFAULT 0,
    trained_at TIMESTAMPTZ,
    took_ms INT,
    -- How many labels and refusals there were then, to tell when enough has changed.
    seen_labels BIGINT NOT NULL DEFAULT 0,
    seen_removals BIGINT NOT NULL DEFAULT 0,
    -- The user asked to have it learn again.
    wanted_at TIMESTAMPTZ,
    -- Set while it learns.
    started_at TIMESTAMPTZ
);

-- Documents whose labels are still to be looked at by the model, which waits until the text has
-- been read for its kind and issuer.
CREATE TABLE label_checks (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    since TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_label_checks_since ON label_checks(since);

CREATE FUNCTION label_check_due() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO label_checks (document_id, user_id)
    SELECT NEW.document_id, l.user_id FROM label_learning l
    JOIN documents d ON d.id = NEW.document_id AND d.user_id = l.user_id
    WHERE l.mode = 'apply'
    ON CONFLICT (document_id) DO UPDATE SET since = NOW();
    RETURN NULL;
END
$$;
CREATE TRIGGER label_check_due AFTER UPDATE OF due ON document_readings FOR EACH ROW
    WHEN (OLD.due = 'read' AND NEW.due IS NULL) EXECUTE FUNCTION label_check_due();
CREATE TRIGGER label_check_due AFTER INSERT OR UPDATE OF analyzed_at ON document_profiles FOR EACH ROW
    WHEN (NEW.analyzed_at IS NOT NULL) EXECUTE FUNCTION label_check_due();
