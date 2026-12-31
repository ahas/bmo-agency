-- The marketplace catalogue is the tool host's: its origins, public lists and owners go, and the list setting.
DROP TABLE "catalogue_github";
DROP TABLE "catalogue_registry";
DROP TABLE "catalogue_index";
DROP TABLE "catalogue_owners";
DELETE FROM "settings" WHERE "key" = 'catalogue_indexes';
