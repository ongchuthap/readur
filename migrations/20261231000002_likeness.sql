-- What is kept of each document to find others like it, and whether it has to be looked at again.
CREATE TABLE document_likeness (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Null when nothing is to be done.
    due_since TIMESTAMPTZ DEFAULT NOW(),
    attempts INT NOT NULL DEFAULT 0,
    -- How it was looked at; a newer way looks at every document once more. 0: not yet.
    version INT NOT NULL DEFAULT 0,
    -- Its most telling words, hashed, and how much there is of each.
    words INT[] NOT NULL DEFAULT '{}',
    counts SMALLINT[] NOT NULL DEFAULT '{}',
    -- Nearly the same texts have one of these in common. Empty for a text too short or too badly
    -- read to compare.
    bands INT[] NOT NULL DEFAULT '{}',
    -- Its numbers, hashed.
    marks INT[] NOT NULL DEFAULT '{}'
);
CREATE INDEX idx_document_likeness_due ON document_likeness(due_since) WHERE due_since IS NOT NULL;
CREATE INDEX idx_document_likeness_user ON document_likeness(user_id);
CREATE INDEX idx_document_likeness_words ON document_likeness USING GIN (words);
CREATE INDEX idx_document_likeness_bands ON document_likeness USING GIN (bands);

-- In how many documents of a user each word is.
CREATE TABLE word_frequencies (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    documents INT NOT NULL,
    having_word BYTEA NOT NULL
);

-- Two documents that may be one paper read twice, and what the user said of them. A pair the
-- user decided on is never asked about again.
CREATE TABLE near_duplicates (
    first_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    second_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    likeness REAL NOT NULL,
    decision TEXT CHECK (decision IN ('same', 'different')),
    found_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    decided_at TIMESTAMPTZ,
    PRIMARY KEY (first_id, second_id),
    CHECK (first_id < second_id)
);
CREATE INDEX idx_near_duplicates_second ON near_duplicates(second_id);
CREATE INDEX idx_near_duplicates_open ON near_duplicates(user_id, found_at) WHERE decision IS NULL;

-- A document is looked at once its text has been read for its kind, issuer and number.
CREATE FUNCTION likeness_due() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO document_likeness (document_id, user_id) VALUES (NEW.document_id, NEW.user_id)
    ON CONFLICT (document_id) DO UPDATE SET due_since = NOW(), attempts = 0;
    RETURN NULL;
END
$$;
CREATE TRIGGER likeness_due AFTER UPDATE OF due ON document_readings FOR EACH ROW
    WHEN (OLD.due = 'read' AND NEW.due IS NULL) EXECUTE FUNCTION likeness_due();

-- The documents there are already, the newest first.
INSERT INTO document_likeness (document_id, user_id, due_since)
SELECT r.document_id, r.user_id, d.created_at
FROM document_readings r JOIN documents d ON d.id = r.document_id WHERE r.due IS NULL;
