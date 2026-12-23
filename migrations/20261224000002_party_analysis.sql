-- What the active provider may read and is asked about people and organisations.
ALTER TABLE ai_providers ADD COLUMN IF NOT EXISTS extract_facts BOOLEAN NOT NULL DEFAULT TRUE;
-- Identity, health and bank papers go to a provider outside the local network only when set.
ALTER TABLE ai_providers ADD COLUMN IF NOT EXISTS send_private BOOLEAN NOT NULL DEFAULT FALSE;

-- Reminders already sent, so each is sent once.
CREATE TABLE IF NOT EXISTS party_reminders (
    fact_id UUID NOT NULL REFERENCES party_facts(id) ON DELETE CASCADE,
    due DATE NOT NULL,
    PRIMARY KEY (fact_id, due)
);
