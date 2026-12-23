-- Nested groups. A group holds shortcuts (document_group_items) to documents: the document itself
-- exists once, and can appear in any number of groups.
CREATE TABLE IF NOT EXISTS document_groups (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    parent_id UUID REFERENCES document_groups(id) ON DELETE CASCADE,
    name VARCHAR(255) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT document_groups_not_own_parent CHECK (parent_id IS DISTINCT FROM id)
);

-- Sibling names are unique, case-insensitively; top-level groups are siblings of each other.
CREATE UNIQUE INDEX IF NOT EXISTS document_groups_sibling_name ON document_groups
    (user_id, COALESCE(parent_id, '00000000-0000-0000-0000-000000000000'::uuid), LOWER(name));
CREATE INDEX IF NOT EXISTS idx_document_groups_parent ON document_groups(parent_id);

CREATE TABLE IF NOT EXISTS document_group_items (
    group_id UUID NOT NULL REFERENCES document_groups(id) ON DELETE CASCADE,
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (group_id, document_id)
);
CREATE INDEX IF NOT EXISTS idx_document_group_items_document ON document_group_items(document_id);
