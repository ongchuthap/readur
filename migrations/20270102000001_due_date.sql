-- The day by which a paper wants something done, or on which it runs out.
ALTER TABLE document_profiles ADD COLUMN IF NOT EXISTS due_date DATE;
ALTER TABLE document_readings ADD COLUMN IF NOT EXISTS paper_due DATE;

-- As before, with the deadline at the end.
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
       r.paper_subject AS subject,
       CASE WHEN 'due_date' = ANY(p.locked_fields) THEN p.due_date
            ELSE COALESCE(p.due_date, r.paper_due) END AS due_date
FROM documents d
LEFT JOIN document_profiles p ON p.document_id = d.id
LEFT JOIN document_readings r ON r.document_id = d.id;
