-- Text as people compare it: composed, in small letters and without accents.
CREATE FUNCTION public.readur_fold(value TEXT) RETURNS TEXT
LANGUAGE plpgsql IMMUTABLE STRICT PARALLEL SAFE AS $$
BEGIN
    IF getdatabaseencoding() = 'UTF8' THEN
        value := normalize(value, NFC);
    END IF;
    RETURN public.unaccent('public.unaccent', lower(value));
END
$$;

-- A search also looks at the name of a document. Its words are split at the marks file names use
-- for spaces, and the ending ("pdf") is no word of it: a search for it would find every PDF.
DROP INDEX IF EXISTS idx_documents_content_search;
ALTER TABLE documents DROP COLUMN search_words;
DROP FUNCTION public.readur_words(TEXT, TEXT);

CREATE FUNCTION public.readur_words(content TEXT, ocr_text TEXT, name TEXT) RETURNS tsvector
LANGUAGE plpgsql IMMUTABLE AS $$
DECLARE
    title TEXT := translate(regexp_replace(COALESCE(name, ''), '\.[A-Za-z0-9]{1,5}$', ''),
                            '._-+,;()[]{}/\', repeat(' ', 14));
    body TEXT := COALESCE(content, '') || ' ' || COALESCE(ocr_text, '');
BEGIN
    IF getdatabaseencoding() = 'UTF8' THEN
        title := normalize(title, NFC);
        body := normalize(body, NFC);
    END IF;
    LOOP
        BEGIN
            -- The name comes first: of a text too long to keep, the end is left out.
            RETURN to_tsvector('public.readur_search', title || ' ' || body);
        EXCEPTION WHEN program_limit_exceeded THEN
            body := left(body, length(body) * 3 / 4);
        END;
    END LOOP;
END
$$;

ALTER TABLE documents ADD COLUMN search_words tsvector
    GENERATED ALWAYS AS (public.readur_words(content, ocr_text, original_filename)) STORED;
CREATE INDEX idx_documents_content_search ON documents USING GIN (search_words);
