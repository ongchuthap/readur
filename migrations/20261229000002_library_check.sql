-- Checks of the whole library: whether every stored file is there and as it was received.
CREATE TABLE IF NOT EXISTS library_checks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    state VARCHAR(10) NOT NULL DEFAULT 'running'
        CHECK (state IN ('running', 'finished', 'stopped', 'failed')),
    -- Whether files in a bucket are read too, not only looked up.
    read_everything BOOLEAN NOT NULL,
    stop_requested BOOLEAN NOT NULL DEFAULT FALSE,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- Shows that the server running it is alive.
    heartbeat_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ,
    files_total BIGINT NOT NULL DEFAULT 0,
    files_checked BIGINT NOT NULL DEFAULT 0,
    -- Files the storage gave no answer about.
    files_skipped BIGINT NOT NULL DEFAULT 0,
    bytes_read BIGINT NOT NULL DEFAULT 0,
    pictures_made BIGINT NOT NULL DEFAULT 0
);
CREATE UNIQUE INDEX IF NOT EXISTS library_checks_one_running ON library_checks (state) WHERE state = 'running';
CREATE INDEX IF NOT EXISTS idx_library_checks_started ON library_checks (started_at DESC);

-- What is wrong now: a finding goes when a check finds the file in order again.
CREATE TABLE IF NOT EXISTS library_findings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    kind VARCHAR(10) NOT NULL CHECK (kind IN ('missing', 'damaged', 'left_over')),
    -- The document whose file it is; NULL for a file left over, which has none.
    document_id UUID UNIQUE REFERENCES documents(id) ON DELETE CASCADE,
    -- For a file left over: where it is below the upload directory.
    file_path TEXT UNIQUE,
    -- NULL when the file is missing or cannot be read.
    found_size BIGINT,
    found_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- The check that saw it last.
    check_id UUID NOT NULL,
    notified BOOLEAN NOT NULL DEFAULT FALSE,
    CONSTRAINT library_findings_about_one_thing CHECK ((kind = 'left_over') = (document_id IS NULL)),
    CONSTRAINT library_findings_left_over_path CHECK ((kind = 'left_over') = (file_path IS NOT NULL))
);

-- Files that differ from what was received and are fine: earlier versions stored photos turned
-- upright.
CREATE TABLE IF NOT EXISTS accepted_files (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    file_hash VARCHAR(64) NOT NULL
);
