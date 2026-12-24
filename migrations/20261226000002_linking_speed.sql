-- Finds the other papers that print an ID number or tax code. Without it each paper read costs
-- a look at every name of the archive.
CREATE INDEX IF NOT EXISTS idx_document_entities_number ON document_entities (user_id, kind, number)
    WHERE number IS NOT NULL;

-- Moves on whenever something changes that the diagrams are drawn from, so that the server knows
-- when what it has in memory is out of date. A sequence, as no two writers wait for each other.
-- It moves on before the change can be seen by others; the lock, held until then, tells them.
CREATE SEQUENCE IF NOT EXISTS linking_changes;

CREATE OR REPLACE FUNCTION note_linking_change() RETURNS TRIGGER AS $$
BEGIN
    PERFORM pg_advisory_xact_lock_shared(hashtextextended('linking_changes', 0));
    PERFORM nextval('linking_changes');
    RETURN NULL;
END;
$$ LANGUAGE plpgsql;

CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OR DELETE ON parties
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OR DELETE ON party_facts
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OR DELETE ON document_parties
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OF party_id, role OR DELETE ON document_entities
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OF paper_day, paper_number OR DELETE ON document_readings
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OF document_date OR DELETE ON document_profiles
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
CREATE OR REPLACE TRIGGER linking_change AFTER INSERT OR UPDATE OF taken_at, is_photo OR DELETE ON photos
    FOR EACH ROW EXECUTE FUNCTION note_linking_change();
