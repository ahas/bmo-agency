-- Whether a registration is a reranker, which the model gateway serves on the rerank route
-- (docs/own-llm.md, 「A reranker」).

ALTER TABLE "registered_models" ADD COLUMN "reranker" bigint DEFAULT 0 NOT NULL;
