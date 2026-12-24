-- Accounts of people and organisations with services: Zalo, Facebook, banks, electricity.

-- A key of services.json; null when the service is not in it.
ALTER TABLE party_facts ADD COLUMN IF NOT EXISTS service VARCHAR(40);
-- What else is known of the account: display name, holder, state, where its password is kept.
-- Null on a fact whose service nobody has looked for yet; the server does so when it starts.
ALTER TABLE party_facts ADD COLUMN IF NOT EXISTS details JSONB;
CREATE INDEX IF NOT EXISTS idx_party_facts_unread_accounts ON party_facts(field)
    WHERE details IS NULL AND field IN ('messaging', 'social_profile', 'bank_account', 'account');

-- The recorded phone numbers and emails an account is opened with. Answers which accounts are lost
-- with a number.
CREATE TABLE IF NOT EXISTS party_account_logins (
    account_fact_id UUID NOT NULL REFERENCES party_facts(id) ON DELETE CASCADE,
    contact_fact_id UUID NOT NULL REFERENCES party_facts(id) ON DELETE CASCADE,
    role VARCHAR(20) NOT NULL CHECK (role IN ('login', 'recovery', 'second_factor')),
    PRIMARY KEY (account_fact_id, contact_fact_id, role)
);
CREATE INDEX IF NOT EXISTS idx_party_account_logins_contact ON party_account_logins(contact_fact_id);
