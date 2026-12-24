-- The languages a document was uploaded or read again with; null for its owner's preferred ones.
ALTER TABLE documents ADD COLUMN IF NOT EXISTS ocr_languages TEXT[];
