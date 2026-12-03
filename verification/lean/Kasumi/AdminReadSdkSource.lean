-- Generated from literal_decode by scripts/admin_read_sdk.py.
namespace Kasumi.AdminReadSdk.Source
def policyFields : List String := ["tenant", "incarnation", "revision", "policy_epoch", "schema_epoch", "policy", "limits"]
def schemaFields : List String := ["incarnation", "revision", "policy_epoch", "schema_epoch", "collections"]
def rowFields : List String := ["data_epoch", "archived_document_count", "definition"]
def definitionFields : List String := ["name", "write_mode", "retention_class", "schema", "indexes", "strict_read_audit"]
end Kasumi.AdminReadSdk.Source
