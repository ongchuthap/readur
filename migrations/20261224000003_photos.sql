-- What is known about a picture beyond its file: when and where it was taken, and who is in it.
-- Every image has a row; `is_photo` tells the photo library from pictures of papers.
CREATE TABLE IF NOT EXISTS photos (
    document_id UUID PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    is_photo BOOLEAN NOT NULL DEFAULT TRUE,
    -- How the picture itself looks, before its text is known.
    looks_like_paper BOOLEAN NOT NULL DEFAULT FALSE,
    -- Someone said which it is; nothing decides again.
    kind_locked BOOLEAN NOT NULL DEFAULT FALSE,
    -- The clock on the wall where it was taken, and what says so.
    taken_at TIMESTAMP NOT NULL,
    taken_from VARCHAR(10) NOT NULL DEFAULT 'file' CHECK (taken_from IN ('exif', 'name', 'file', 'user')),
    -- As shown, upright.
    width INT,
    height INT,
    lat DOUBLE PRECISION,
    lon DOUBLE PRECISION,
    location_from VARCHAR(10) CHECK (location_from IN ('exif', 'user')),
    place TEXT,
    region TEXT,
    country VARCHAR(2),
    camera TEXT,
    -- Lens, exposure and the like, for display.
    details JSONB NOT NULL DEFAULT '{}'::jsonb,
    favorite BOOLEAN NOT NULL DEFAULT FALSE,
    -- Reading the file.
    status VARCHAR(12) NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'processing', 'done', 'failed')),
    attempts INT NOT NULL DEFAULT 0,
    error TEXT,
    -- Whether faces were looked for; false while the models are missing or it is turned off.
    faces_read BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT photos_whole_position CHECK ((lat IS NULL) = (lon IS NULL))
);
CREATE INDEX IF NOT EXISTS idx_photos_library ON photos(user_id, taken_at DESC, document_id) WHERE is_photo;
CREATE INDEX IF NOT EXISTS idx_photos_position ON photos(user_id, lat, lon) WHERE is_photo AND lat IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_photos_waiting ON photos(status) WHERE status IN ('pending', 'processing');

-- Every way into the document table makes the row, so no source of files can forget it.
CREATE OR REPLACE FUNCTION add_photo_row() RETURNS TRIGGER AS $$
BEGIN
    INSERT INTO photos (document_id, user_id, taken_at)
    VALUES (NEW.id, NEW.user_id,
            COALESCE(LEAST(NEW.original_created_at, NEW.original_modified_at), NEW.created_at, NOW()) AT TIME ZONE 'UTC')
    ON CONFLICT (document_id) DO NOTHING;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS documents_add_photo ON documents;
CREATE TRIGGER documents_add_photo AFTER INSERT ON documents
    FOR EACH ROW
    WHEN (NEW.user_id IS NOT NULL AND NEW.mime_type LIKE 'image/%' AND NEW.mime_type NOT LIKE 'image/svg%')
    EXECUTE FUNCTION add_photo_row();

INSERT INTO photos (document_id, user_id, taken_at)
SELECT id, user_id,
       COALESCE(LEAST(original_created_at, original_modified_at), created_at, NOW()) AT TIME ZONE 'UTC'
FROM documents
WHERE user_id IS NOT NULL AND mime_type LIKE 'image/%' AND mime_type NOT LIKE 'image/svg%'
ON CONFLICT (document_id) DO NOTHING;

-- Faces that are the same person. A group has at least one face; `party_id` is who it is.
CREATE TABLE IF NOT EXISTS face_groups (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    party_id UUID REFERENCES parties(id) ON DELETE SET NULL,
    -- Passers-by nobody wants to be asked about.
    hidden BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_face_groups_user ON face_groups(user_id);
CREATE INDEX IF NOT EXISTS idx_face_groups_party ON face_groups(party_id) WHERE party_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS faces (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    document_id UUID NOT NULL REFERENCES photos(document_id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    group_id UUID NOT NULL REFERENCES face_groups(id) ON DELETE CASCADE,
    -- Where it is in the upright picture, as shares of its width and height.
    x REAL NOT NULL,
    y REAL NOT NULL,
    w REAL NOT NULL,
    h REAL NOT NULL,
    score REAL NOT NULL,
    -- 128 numbers of 32 bits, little endian, of length one.
    embedding BYTEA NOT NULL,
    -- Someone put it in its group.
    confirmed BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_faces_document ON faces(document_id);
CREATE INDEX IF NOT EXISTS idx_faces_group ON faces(group_id);
CREATE INDEX IF NOT EXISTS idx_faces_user ON faces(user_id);

-- Groups that look alike and are not the same person.
CREATE TABLE IF NOT EXISTS face_groups_apart (
    low_id UUID NOT NULL REFERENCES face_groups(id) ON DELETE CASCADE,
    high_id UUID NOT NULL REFERENCES face_groups(id) ON DELETE CASCADE,
    PRIMARY KEY (low_id, high_id),
    CONSTRAINT face_groups_apart_ordered CHECK (low_id < high_id)
);

-- Who is in a picture follows from its faces.
ALTER TABLE document_parties DROP CONSTRAINT IF EXISTS document_parties_origin_check;
ALTER TABLE document_parties ADD CONSTRAINT document_parties_origin_check
    CHECK (origin IN ('user', 'auto', 'face'));

-- Faces are looked for unless the user has a row here that says no.
CREATE TABLE IF NOT EXISTS photo_settings (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    recognize_faces BOOLEAN NOT NULL DEFAULT TRUE
);

-- Where an address is, when the built-in place names do not say it well enough: set by hand, or
-- found by the configured geocoder.
CREATE TABLE IF NOT EXISTS address_positions (
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Lower-cased and unaccented, without punctuation.
    norm TEXT NOT NULL,
    address TEXT NOT NULL,
    -- Null when the geocoder does not know the address, so it is not asked again soon.
    lat DOUBLE PRECISION,
    lon DOUBLE PRECISION,
    origin VARCHAR(10) NOT NULL CHECK (origin IN ('user', 'online')),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, norm),
    CONSTRAINT address_positions_whole CHECK ((lat IS NULL) = (lon IS NULL))
);
