-- A registration naming a card service holds no window of its own: a run on it is sized to the window the
-- instance on the card it holds opened its model with, as the card service reports it (docs/own-llm.md, 「The
-- context window」). Every other registration keeps its own.
ALTER TABLE "registered_models" ALTER COLUMN "context_tokens" DROP NOT NULL;
UPDATE "registered_models" SET "context_tokens" = NULL WHERE "card_service" IS NOT NULL;
