-- What is done by itself to documents that match a filter.
CREATE TABLE IF NOT EXISTS rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name VARCHAR(255) NOT NULL,
    query JSONB NOT NULL,
    actions JSONB NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    -- Only documents added from here on; NULL for all of them.
    since TIMESTAMPTZ DEFAULT NOW(),
    -- Somebody asked for it to go through every matching document again, and it is not done.
    redo_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS rules_name ON rules (user_id, LOWER(name));

-- A rule is applied to a document once, so that what somebody changes afterwards stays.
CREATE TABLE IF NOT EXISTS rule_runs (
    rule_id UUID NOT NULL REFERENCES rules(id) ON DELETE CASCADE,
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- The name the rule gave, to tell it from one somebody gave.
    renamed_to TEXT,
    PRIMARY KEY (rule_id, document_id)
);
CREATE INDEX IF NOT EXISTS idx_rule_runs_document ON rule_runs(document_id);
