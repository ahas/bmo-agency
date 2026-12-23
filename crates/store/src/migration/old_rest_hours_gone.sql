-- The rest hours kept a provider at a time were copied to "rest_windows" by the migration that made it, and
-- nothing reads them since, so their two tables are dropped.

DROP TABLE "provider_peak_hours";
DROP TABLE "account_rest_hours";
