-- Mailboxes as a source of documents.
ALTER TYPE source_error_source_type ADD VALUE IF NOT EXISTS 'email';

-- How far each folder of a mailbox was read. uid_validity says which numbering of the server the
-- UIDs in email_messages belong to. mailbox_key and filter_key change when the source points to
-- another mailbox or looks for something else, and then the messages are looked at again.
CREATE TABLE IF NOT EXISTS email_folders (
    source_id UUID NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    folder TEXT NOT NULL,
    uid_validity BIGINT NOT NULL,
    first_day DATE,
    mailbox_key TEXT NOT NULL,
    filter_key TEXT NOT NULL,
    PRIMARY KEY (source_id, folder)
);

-- Messages that need not be looked at again. message_key is a hash of the Message-ID and the size,
-- which stay the same when a message is moved to another folder; uid is NULL once the server has
-- numbered the folder anew. to_finish: the attachments are stored, but the message was not yet
-- marked as read or moved.
CREATE TABLE IF NOT EXISTS email_messages (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source_id UUID NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    folder TEXT NOT NULL,
    uid BIGINT,
    message_key TEXT,
    to_finish BOOLEAN NOT NULL DEFAULT FALSE,
    seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS email_messages_uid ON email_messages (source_id, folder, uid);
CREATE INDEX IF NOT EXISTS email_messages_key ON email_messages (source_id, message_key);
