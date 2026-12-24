-- Who took a label off: one an assistant took off stays off, but is not learned from.
ALTER TABLE document_label_removals
    ADD COLUMN IF NOT EXISTS origin TEXT NOT NULL DEFAULT 'user' CHECK (origin IN ('user', 'ai'));

-- Only the user takes back that a label does not belong on a document.
CREATE OR REPLACE FUNCTION remember_label_removal() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.origin = 'user' THEN
            DELETE FROM document_label_removals
            WHERE document_id = NEW.document_id AND label_id = NEW.label_id;
        END IF;
    ELSE
        -- Not when the document or the label itself is being deleted.
        INSERT INTO document_label_removals (document_id, label_id)
        SELECT d.id, l.id FROM documents d, labels l
        WHERE d.id = OLD.document_id AND l.id = OLD.label_id
        ON CONFLICT DO NOTHING;
    END IF;
    RETURN NULL;
END
$$;

-- The form of the stored model, so that one of an older form is learned anew.
ALTER TABLE label_learning ADD COLUMN IF NOT EXISTS model_version INT NOT NULL DEFAULT 0;

-- Documents are read again for many reasons, a new name among them. Only new text is a reason to
-- look at the labels, and only after it was read for its kind and issuer.
ALTER TABLE label_checks ADD COLUMN IF NOT EXISTS ready BOOLEAN NOT NULL DEFAULT FALSE;
DROP TRIGGER IF EXISTS label_check_due ON document_readings;
DROP TRIGGER IF EXISTS label_check_due ON document_profiles;
DROP FUNCTION IF EXISTS label_check_due();

CREATE OR REPLACE FUNCTION label_check_text() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO label_checks (document_id, user_id)
    SELECT NEW.id, user_id FROM label_learning WHERE user_id = NEW.user_id AND mode = 'apply'
    ON CONFLICT (document_id) DO UPDATE SET since = NOW(), ready = FALSE;
    RETURN NULL;
END
$$;
CREATE OR REPLACE TRIGGER label_check_added AFTER INSERT ON documents FOR EACH ROW
    WHEN (NEW.user_id IS NOT NULL AND COALESCE(NULLIF(NEW.ocr_text, ''), NEW.content, '') <> '')
    EXECUTE FUNCTION label_check_text();
CREATE OR REPLACE TRIGGER label_check_changed AFTER UPDATE OF ocr_text, content ON documents FOR EACH ROW
    WHEN (NEW.user_id IS NOT NULL AND COALESCE(NULLIF(NEW.ocr_text, ''), NEW.content, '')
          IS DISTINCT FROM COALESCE(NULLIF(OLD.ocr_text, ''), OLD.content, ''))
    EXECUTE FUNCTION label_check_text();

CREATE OR REPLACE FUNCTION label_check_read() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    UPDATE label_checks SET ready = TRUE WHERE document_id = NEW.document_id;
    RETURN NULL;
END
$$;
CREATE OR REPLACE TRIGGER label_check_read AFTER UPDATE OF due ON document_readings FOR EACH ROW
    WHEN (OLD.due = 'read' AND NEW.due IS DISTINCT FROM 'read') EXECUTE FUNCTION label_check_read();

-- Analysis may find the kind and issuer of a new document later than the rules did.
CREATE OR REPLACE FUNCTION label_check_analyzed() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO label_checks (document_id, user_id, ready)
    SELECT d.id, d.user_id, TRUE FROM documents d JOIN label_learning l ON l.user_id = d.user_id
    WHERE d.id = NEW.document_id AND l.mode = 'apply' AND d.created_at > NOW() - INTERVAL '1 day'
    ON CONFLICT (document_id) DO NOTHING;
    RETURN NULL;
END
$$;
CREATE OR REPLACE TRIGGER label_check_analyzed AFTER INSERT OR UPDATE OF analyzed_at ON document_profiles
    FOR EACH ROW WHEN (NEW.analyzed_at IS NOT NULL) EXECUTE FUNCTION label_check_analyzed();

ALTER TABLE document_likeness
    ADD COLUMN IF NOT EXISTS tried_at TIMESTAMPTZ,
    -- Its words are in word_frequencies.
    ADD COLUMN IF NOT EXISTS counted BOOLEAN NOT NULL DEFAULT FALSE;
INSERT INTO document_likeness (document_id, user_id, due_since)
SELECT r.document_id, r.user_id, d.created_at
FROM document_readings r JOIN documents d ON d.id = r.document_id
WHERE r.due IS DISTINCT FROM 'read'
ON CONFLICT DO NOTHING;
