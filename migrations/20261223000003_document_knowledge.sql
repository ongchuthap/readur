-- What is known about a document beyond its file: extracted or hand-written metadata, the
-- entities it mentions, and its links to other documents.
CREATE TABLE IF NOT EXISTS document_profiles (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    -- The name the file arrived with, kept when the document is renamed.
    source_filename TEXT,
    suggested_name TEXT,
    summary TEXT,
    document_type TEXT,
    correspondent TEXT,
    document_date DATE,
    language TEXT,
    custom_metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    -- Fields a person or agent set; analysis never overwrites them.
    locked_fields TEXT[] NOT NULL DEFAULT '{}',
    -- The model's raw answer, kept so corrections can be exported as training data.
    ai_output JSONB,
    ai_model TEXT,
    -- True when only part of the text fitted the provider's input limit.
    ai_input_truncated BOOLEAN NOT NULL DEFAULT FALSE,
    analyzed_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS document_entities (
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind VARCHAR(20) NOT NULL,
    name TEXT NOT NULL,
    -- Lower-cased, unaccented name: what entities are matched by.
    norm TEXT NOT NULL,
    PRIMARY KEY (document_id, kind, norm)
);
CREATE INDEX IF NOT EXISTS idx_document_entities_lookup ON document_entities(user_id, kind, norm);

CREATE TABLE IF NOT EXISTS document_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    target_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    origin VARCHAR(10) NOT NULL CHECK (origin IN ('user', 'auto')),
    reason TEXT,
    score REAL NOT NULL DEFAULT 0,
    -- A removed automatic link stays as a dismissed row so analysis does not bring it back.
    dismissed BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT document_links_not_self CHECK (source_id <> target_id)
);
-- One link per pair of documents, whichever way round: it is read from both ends.
CREATE UNIQUE INDEX IF NOT EXISTS document_links_pair ON document_links
    (LEAST(source_id, target_id), GREATEST(source_id, target_id));
CREATE INDEX IF NOT EXISTS idx_document_links_source ON document_links(source_id);
CREATE INDEX IF NOT EXISTS idx_document_links_target ON document_links(target_id);

-- Server-wide model providers, managed by admins. At most one is active.
CREATE TABLE IF NOT EXISTS ai_providers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name VARCHAR(100) NOT NULL UNIQUE,
    kind VARCHAR(30) NOT NULL CHECK (kind IN ('ollama', 'openai_compatible', 'anthropic')),
    base_url TEXT,
    api_key TEXT,
    model TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT FALSE,
    -- Analyse every document as soon as its text is extracted.
    auto_analyze BOOLEAN NOT NULL DEFAULT TRUE,
    -- Rename documents to the suggested name, unless someone named them.
    auto_rename BOOLEAN NOT NULL DEFAULT FALSE,
    -- Create labels for suggested tags that match no existing label.
    create_labels BOOLEAN NOT NULL DEFAULT TRUE,
    max_input_chars INT NOT NULL DEFAULT 12000 CHECK (max_input_chars BETWEEN 1000 AND 400000),
    concurrency INT NOT NULL DEFAULT 1 CHECK (concurrency BETWEEN 1 AND 8),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS ai_providers_one_active ON ai_providers(is_active) WHERE is_active;

CREATE TABLE IF NOT EXISTS ai_jobs (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    status VARCHAR(12) NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'processing', 'completed', 'failed')),
    attempts INT NOT NULL DEFAULT 0,
    error TEXT,
    -- Identifies one claim of the job, so a worker that lost it cannot write its outcome.
    claim_id UUID,
    run_after TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_ai_jobs_due ON ai_jobs(run_after) WHERE status IN ('pending', 'processing');
