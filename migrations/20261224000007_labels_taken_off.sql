-- Labels taken off a document, so that analysing it again does not put them back.
CREATE TABLE document_label_removals (
    document_id UUID NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    label_id UUID NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
    PRIMARY KEY (document_id, label_id)
);
CREATE INDEX idx_document_label_removals_label ON document_label_removals(label_id);

CREATE FUNCTION remember_label_removal() RETURNS TRIGGER LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        DELETE FROM document_label_removals
        WHERE document_id = NEW.document_id AND label_id = NEW.label_id;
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
CREATE TRIGGER remember_label_removal AFTER INSERT OR DELETE ON document_labels
    FOR EACH ROW EXECUTE FUNCTION remember_label_removal();
