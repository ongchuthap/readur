-- iPhones write 1604 for a birthday without its year; imports took that for the year.
UPDATE party_facts
SET start_text = regexp_replace(start_text, '/1604$', ''), start_min = NULL, start_max = NULL, updated_at = NOW()
WHERE origin = 'import' AND start_text ~ '^\d{2}/\d{2}/1604$';
