-- What a paper says of itself: its number and who signed it, besides its kind, sender and day.
ALTER TABLE document_profiles
    ADD COLUMN IF NOT EXISTS document_number TEXT,
    ADD COLUMN IF NOT EXISTS signer TEXT;

-- What Readur's own rules read in its head and at its foot, kept apart from what was entered by
-- hand or found by a model.
ALTER TABLE document_readings
    ADD COLUMN IF NOT EXISTS paper_kind TEXT,
    ADD COLUMN IF NOT EXISTS paper_issuer TEXT,
    ADD COLUMN IF NOT EXISTS paper_signer TEXT,
    ADD COLUMN IF NOT EXISTS paper_subject TEXT;
ALTER TABLE document_readings
    -- Written in the form of an office, whose head says exactly what the paper is.
    ADD COLUMN IF NOT EXISTS paper_official BOOLEAN NOT NULL DEFAULT FALSE;

-- What is shown of a document. What somebody entered comes first, or that they emptied it. Of an
-- official paper its own head knows better than a model, of any other paper the model knows
-- better than the rules.
CREATE OR REPLACE VIEW document_details AS
SELECT d.id AS document_id,
       CASE WHEN 'document_type' = ANY(p.locked_fields) THEN p.document_type
            WHEN r.paper_official THEN COALESCE(r.paper_kind, p.document_type)
            ELSE COALESCE(p.document_type, r.paper_kind) END AS document_type,
       CASE WHEN 'correspondent' = ANY(p.locked_fields) THEN p.correspondent
            WHEN r.paper_official THEN COALESCE(r.paper_issuer, p.correspondent)
            ELSE COALESCE(p.correspondent, r.paper_issuer) END AS correspondent,
       CASE WHEN 'document_number' = ANY(p.locked_fields) THEN p.document_number
            WHEN r.paper_official THEN COALESCE(r.paper_number, p.document_number)
            ELSE COALESCE(p.document_number, r.paper_number) END AS document_number,
       CASE WHEN 'signer' = ANY(p.locked_fields) THEN p.signer
            WHEN r.paper_official THEN COALESCE(r.paper_signer, p.signer)
            ELSE COALESCE(p.signer, r.paper_signer) END AS signer,
       CASE WHEN 'document_date' = ANY(p.locked_fields) THEN p.document_date
            WHEN r.paper_official THEN COALESCE(r.paper_day, p.document_date)
            ELSE COALESCE(p.document_date, r.paper_day) END AS document_date,
       CASE WHEN 'summary' = ANY(p.locked_fields) THEN p.summary
            ELSE COALESCE(p.summary, r.paper_subject) END AS summary,
       r.paper_subject AS subject
FROM documents d
LEFT JOIN document_profiles p ON p.document_id = d.id
LEFT JOIN document_readings r ON r.document_id = d.id;
