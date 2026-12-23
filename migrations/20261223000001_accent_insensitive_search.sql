-- Full-text search that ignores diacritics: "hoa don" finds "hóa đơn", "munchen" finds "München".
-- Same stemming and stop words as 'english', which it replaces, after unaccent folds each word.
CREATE EXTENSION IF NOT EXISTS unaccent;

DROP INDEX IF EXISTS idx_documents_content_search;
DROP TEXT SEARCH CONFIGURATION IF EXISTS public.readur_search;
CREATE TEXT SEARCH CONFIGURATION public.readur_search (COPY = pg_catalog.english);
ALTER TEXT SEARCH CONFIGURATION public.readur_search
    ALTER MAPPING FOR word, hword, hword_part WITH unaccent, english_stem;

CREATE INDEX idx_documents_content_search ON documents
    USING GIN (to_tsvector('public.readur_search', COALESCE(content, '') || ' ' || COALESCE(ocr_text, '')));
