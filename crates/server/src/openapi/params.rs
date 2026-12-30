//! The parameters more than one operation takes, each written once.

use super::*;

pub const ACCOUNT_IN_PATH: Param = Param {
  name: "account",
  place: "path",
  required: true,
  kind: "integer",
  description: "the login account's user id, a positive whole number",
};

pub const AFTER_IN_QUERY: Param = Param {
  name: "after",
  place: "query",
  required: false,
  kind: "integer",
  description: "a cursor: an id or a time in epoch milliseconds, as the route states",
};

pub const AGENT_NAME_IN_PATH_TOLD: Param = Param {
  name: "agentName",
  place: "path",
  required: true,
  kind: "string",
  description: "the agent's name",
};

pub const AGENT_NAME_IN_PATH: Param = Param {
  name: "agentName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const AGENT_NAME_IN_QUERY: Param = Param {
  name: "agentName",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const APP_ID_IN_PATH: Param = Param {
  name: "appId",
  place: "path",
  required: true,
  kind: "string",
  description: "the app's id in its company's catalogue",
};

pub const ASSIGNMENT_ID_IN_PATH: Param = Param {
  name: "assignmentId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const BEFORE_IN_QUERY: Param = Param {
  name: "before",
  place: "query",
  required: false,
  kind: "integer",
  description: "a cursor: an id or a time in epoch milliseconds, as the route states",
};

pub const COMPANY_IN_QUERY_TEXT: Param = Param {
  name: "company",
  place: "query",
  required: false,
  kind: "string",
  description: "the company, for the administrator",
};

pub const COMPANY_IN_QUERY_NUMBER: Param = Param {
  name: "company",
  place: "query",
  required: false,
  kind: "integer",
  description: "the unit's company, a positive whole number; agency keys nothing by it",
};

pub const DECLARATION_NAME_IN_PATH: Param = Param {
  name: "declarationName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const DOCUMENT_NAME_IN_PATH: Param = Param {
  name: "documentName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const EXECUTION_ID_IN_PATH: Param = Param {
  name: "executionId",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const HOLDER_NAME_IN_QUERY: Param = Param {
  name: "holderName",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const ITEM_ID_IN_PATH: Param = Param {
  name: "itemId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const JOB_ID_IN_PATH: Param = Param {
  name: "jobId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const OWN_KIND_IN_PATH: Param = Param {
  name: "kind",
  place: "path",
  required: true,
  kind: "string",
  description: "`app`, `mcp`, `skill` or `voice`",
};

pub const OWN_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the item's name",
};

pub const TITLE_IN_QUERY: Param = Param {
  name: "title",
  place: "query",
  required: false,
  kind: "string",
  description: "the title a voice is shared under",
};

pub const DESCRIPTION_IN_QUERY: Param = Param {
  name: "description",
  place: "query",
  required: false,
  kind: "string",
  description: "the one-line description a voice is shared under",
};

pub const PIPELINE_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the pipeline's name",
};

pub const OWNER_IN_PATH: Param = Param {
  name: "owner",
  place: "path",
  required: true,
  kind: "string",
  description: "the owner's label, which the service does not read into: not empty, no `/` or control character, at most 120 characters",
};

pub const WORK_CHECK_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the check's name",
};

pub const PIPELINE_VERSION_IN_QUERY: Param = Param {
  name: "version",
  place: "query",
  required: false,
  kind: "integer",
  description: "the version to read; the latest where none is given",
};

pub const KINDS_IN_QUERY: Param = Param {
  name: "kinds",
  place: "query",
  required: false,
  kind: "string",
  description: "a comma-separated list",
};

pub const LIMIT_IN_QUERY: Param = Param {
  name: "limit",
  place: "query",
  required: false,
  kind: "integer",
  description: "",
};

pub const LOGIN_IN_PATH: Param = Param {
  name: "login",
  place: "path",
  required: true,
  kind: "string",
  description: "the sign-in",
};

pub const MODEL_KEY_IN_PATH: Param = Param {
  name: "modelKey",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const NAMES_IN_QUERY: Param = Param {
  name: "names",
  place: "query",
  required: false,
  kind: "string",
  description: "a comma-separated list",
};

pub const APP_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the app's name",
};

pub const NAME_IN_PATH_LOCAL_AI: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the name the person gave the local AI",
};

pub const SKILL_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the skill's name",
};

pub const VOICE_NAME_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the voice's name",
};

pub const OPEN_IN_QUERY: Param = Param {
  name: "open",
  place: "query",
  required: false,
  kind: "boolean",
  description: "",
};

pub const OWNED_IN_QUERY: Param = Param {
  name: "owned",
  place: "query",
  required: false,
  kind: "boolean",
  description: "true for only the accounts the caller holds owner on in the account service's relations",
};

pub const REGISTRY_IN_PATH: Param = Param {
  name: "registry",
  place: "path",
  required: true,
  kind: "string",
  description: "the registry's id",
};

pub const OWNER_ACCOUNT_IN_PATH: Param = Param {
  name: "ownerAccount",
  place: "path",
  required: true,
  kind: "string",
  description: "the account",
};

pub const OWNER_ACCOUNT_IN_PATH_PERSON: Param = Param {
  name: "ownerAccount",
  place: "path",
  required: true,
  kind: "string",
  description: "the person's account",
};

pub const OWNER_ACCOUNT_IN_QUERY: Param = Param {
  name: "ownerAccount",
  place: "query",
  required: false,
  kind: "integer",
  description: "rows filed under this account; a member names their own alone",
};

pub const OWNER_IN_QUERY: Param = Param {
  name: "owner",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const PLACE_ID_IN_PATH: Param = Param {
  name: "placeId",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const PLATFORM_IN_QUERY: Param = Param {
  name: "platform",
  place: "query",
  required: false,
  kind: "boolean",
  description: "true: the platform's own rows alone, beside no other owner; its administrator's and the deployment's",
};

pub const POINT_IN_PATH: Param = Param {
  name: "point",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const POSITION_IN_PATH: Param = Param {
  name: "position",
  place: "path",
  required: true,
  kind: "integer",
  description: "the road's position, counted from 0",
};

pub const PROVIDER_IN_QUERY: Param = Param {
  name: "provider",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const PROVIDER_NAME_IN_PATH: Param = Param {
  name: "providerName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const PEAK_HOURS_ID_IN_PATH: Param = Param {
  name: "id",
  place: "path",
  required: true,
  kind: "integer",
  description: "the window of peak hours",
};

pub const REPOSITORY_NAME_IN_PATH: Param = Param {
  name: "repositoryName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const REPOSITORY_NAME_IN_QUERY: Param = Param {
  name: "repositoryName",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const ROLE_IN_QUERY: Param = Param {
  name: "role",
  place: "query",
  required: false,
  kind: "string",
  description: "",
};

pub const ROLE_NAME_IN_PATH: Param = Param {
  name: "roleName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const ROOM_ID_IN_PATH: Param = Param {
  name: "roomId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const ROOM_ID_IN_QUERY: Param = Param {
  name: "roomId",
  place: "query",
  required: false,
  kind: "integer",
  description: "",
};

pub const RUN_ID_IN_PATH: Param = Param {
  name: "runId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const SERVICE_IN_PATH: Param = Param {
  name: "service",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const SESSION_ID_IN_PATH: Param = Param {
  name: "sessionId",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const FILE_PATH_IN_QUERY: Param = Param {
  name: "path",
  place: "query",
  required: true,
  kind: "string",
  description: "the file's path on this machine",
};

pub const SOURCE_ID_IN_PATH: Param = Param {
  name: "sourceId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const SUPERVISOR_NAME_IN_PATH: Param = Param {
  name: "supervisorName",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const SUPPLY_ID_IN_PATH_NUMBER: Param = Param {
  name: "supplyId",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const SUPPLY_ID_IN_PATH_TEXT: Param = Param {
  name: "supplyId",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const TASK_IN_PATH: Param = Param {
  name: "task",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const TOKEN_IN_PATH: Param = Param {
  name: "token",
  place: "path",
  required: true,
  kind: "string",
  description: "",
};

pub const UNIT_IN_PATH_TOLD: Param = Param {
  name: "unit",
  place: "path",
  required: true,
  kind: "integer",
  description: "the organisation unit's id, a positive whole number",
};

pub const UNIT_IN_PATH_NUMBER: Param = Param {
  name: "unit",
  place: "path",
  required: true,
  kind: "integer",
  description: "",
};

pub const UNIT_IN_PATH_TEXT: Param = Param {
  name: "unit",
  place: "path",
  required: true,
  kind: "string",
  description: "the unit's id",
};

pub const UNIT_IN_QUERY: Param = Param {
  name: "unit",
  place: "query",
  required: false,
  kind: "integer",
  description: "rows filed under this organisation unit; a member names a unit they head alone",
};

pub const UNIT_SUBTREE_IN_QUERY: Param = Param {
  name: "unitSubtree",
  place: "query",
  required: false,
  kind: "boolean",
  description: "with unit: that unit and every unit under it",
};

pub const AGENT_ASKED_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "what follows `agent:` in the model's name",
};

pub const FUNCTION_IN_PATH: Param = Param {
  name: "name",
  place: "path",
  required: true,
  kind: "string",
  description: "the feature's name",
};

pub const SHA256_IN_PATH: Param = Param {
  name: "sha256",
  place: "path",
  required: true,
  kind: "string",
  description: "the picture's SHA-256, 64 lower-case hex digits",
};

pub const PERSONA_ITEM_IN_QUERY: Param = Param {
  name: "item",
  place: "query",
  required: true,
  kind: "string",
  description: "the persona's item, as the choices name it",
};
