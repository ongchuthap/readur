-- Deleted documents, kept for a while so that a deletion can be undone. A document in the trash is
-- gone from its own tables, so nothing else in the app has to know that there is a trash; its files
-- stay where they are until it is purged.
CREATE TABLE trashed_documents (
    id UUID PRIMARY KEY,
    user_id UUID REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    file_size BIGINT NOT NULL,
    mime_type TEXT NOT NULL,
    file_hash TEXT,
    file_path TEXT NOT NULL,
    reason TEXT NOT NULL,
    deleted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- The entry that keeps sources from importing the file again while the document is here.
    ignored_file_id UUID,
    -- The row of `documents`.
    document JSONB NOT NULL,
    -- The tables that hung on the document when it was deleted. A trigger fills some of them for a
    -- new document; what was stored here replaces that, even if it is nothing.
    tables TEXT[] NOT NULL
);
CREATE INDEX idx_trashed_documents_user ON trashed_documents (user_id, deleted_at DESC, id);
CREATE INDEX idx_trashed_documents_deleted ON trashed_documents (deleted_at);

-- The rows of other tables that hung on a trashed document.
CREATE TABLE trashed_rows (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    document_id UUID NOT NULL REFERENCES trashed_documents(id) ON DELETE CASCADE,
    table_name TEXT NOT NULL,
    -- NULL: `data` is a whole row that was deleted with the document. Otherwise the row is still in
    -- its table, `data` is its key, and this column pointed at the document.
    pointer TEXT,
    data JSONB NOT NULL
);
CREATE INDEX idx_trashed_rows_document ON trashed_rows (document_id, table_name);
CREATE INDEX idx_trashed_rows_faces ON trashed_rows ((data->>'group_id')) WHERE table_name = 'faces';
