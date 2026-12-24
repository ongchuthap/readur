-- Every word counts in a search. Without their accents, common Vietnamese words read like English
-- ones a search skips ("so" for sổ, "do" for đỏ, "an" for ăn), so the search keeps no list of
-- words to skip.
CREATE TEXT SEARCH DICTIONARY public.readur_stem (TEMPLATE = pg_catalog.snowball, Language = 'english');
ALTER TEXT SEARCH CONFIGURATION public.readur_search
    ALTER MAPPING FOR word, hword, hword_part WITH unaccent, public.readur_stem;
ALTER TEXT SEARCH CONFIGURATION public.readur_search
    ALTER MAPPING FOR asciiword, asciihword, hword_asciipart WITH public.readur_stem;

-- The words of a document. Postgres refuses more than 1 MB of distinct words; of a longer text
-- (a table of tens of thousands of numbers) the first part is searchable. Accents written as
-- characters of their own, as macOS does, would split words, so they are composed first.
CREATE FUNCTION public.readur_words(content TEXT, ocr_text TEXT) RETURNS tsvector
LANGUAGE plpgsql IMMUTABLE AS $$
DECLARE
    body TEXT := COALESCE(content, '') || ' ' || COALESCE(ocr_text, '');
BEGIN
    IF getdatabaseencoding() = 'UTF8' THEN
        body := normalize(body, NFC);
    END IF;
    LOOP
        BEGIN
            RETURN to_tsvector('public.readur_search', body);
        EXCEPTION WHEN program_limit_exceeded THEN
            body := left(body, length(body) * 3 / 4);
        END;
    END LOOP;
END
$$;

-- Kept with the document: ranking reads it for every match, and splitting the text into words
-- again each time took a second per few thousand matches.
DROP INDEX IF EXISTS idx_documents_content_search;
ALTER TABLE documents ADD COLUMN search_words tsvector
    GENERATED ALWAYS AS (public.readur_words(content, ocr_text)) STORED;
CREATE INDEX idx_documents_content_search ON documents USING GIN (search_words);
