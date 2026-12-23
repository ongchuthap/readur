-- How exactly the geocoder knew an address: the house, or only its street.
ALTER TABLE address_positions ADD COLUMN IF NOT EXISTS precision VARCHAR(10) NOT NULL DEFAULT 'exact';
ALTER TABLE address_positions DROP CONSTRAINT IF EXISTS address_positions_precision;
ALTER TABLE address_positions ADD CONSTRAINT address_positions_precision CHECK (precision IN ('exact', 'street'));

-- Found before answers were compared with where the address says it is; asked about again.
DELETE FROM address_positions WHERE origin = 'online';
