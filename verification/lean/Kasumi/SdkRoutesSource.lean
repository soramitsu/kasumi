-- Generated from the public SDK and protobuf by scripts/sdk_routes.py.
import Kasumi.NativeTypes
namespace Kasumi.SdkRoutes
inductive Site where
  | prepare_query | prepare_query_page | get | collections | read_change_feed | read_policy_limits | read_schema | export_security_audit | prepare_open | prepare_read | prepare_points | prepare_scan
  deriving DecidableEq, Repr
structure Entry where
  path : String
  command : Native.Signature
  index : Nat
  outgoing : String
  outgoingIndex : Nat
def entry : Site → Entry
  | .prepare_query => ⟨"/kasumi.v1.KasumiData/Query", ⟨.Data, "query", "QueryRequest", "QueryResponse"⟩, 71, "ReadSnapshotRequest", 74⟩
  | .prepare_query_page => ⟨"/kasumi.v1.KasumiData/Query", ⟨.Data, "query", "QueryRequest", "QueryResponse"⟩, 71, "ReadSnapshotRequest", 74⟩
  | .get => ⟨"/kasumi.v1.KasumiData/Get", ⟨.Data, "get", "GetRequest", "GetResponse"⟩, 68, "GetRequest", 68⟩
  | .collections => ⟨"/kasumi.v1.KasumiData/Collections", ⟨.Data, "collections", "CollectionsRequest", "CollectionsResponse"⟩, 66, "CollectionsRequest", 66⟩
  | .read_change_feed => ⟨"/kasumi.v1.KasumiData/ReadChangeFeed", ⟨.Data, "read_change_feed", "ReadChangeFeedRequest", "ReadChangeFeedResponse"⟩, 72, "ReadSnapshotRequest", 74⟩
  | .read_policy_limits => ⟨"/kasumi.v1.KasumiAdmin/ReadPolicyLimits", ⟨.Admin, "read_policy_limits", "ReadPolicyLimitsRequest", "ReadPolicyLimitsResponse"⟩, 23, "ReadSnapshotRequest", 74⟩
  | .read_schema => ⟨"/kasumi.v1.KasumiAdmin/ReadSchema", ⟨.Admin, "read_schema", "ReadSchemaRequest", "ReadSchemaResponse"⟩, 24, "ReadSnapshotRequest", 74⟩
  | .export_security_audit => ⟨"/kasumi.v1.KasumiAdmin/SecurityAuditExport", ⟨.Admin, "security_audit_export", "SecurityAuditJsonRequest", "SecurityAuditJsonResponse"⟩, 35, "ReadSnapshotRequest", 74⟩
  | .prepare_open => ⟨"/kasumi.v1.KasumiData/OpenSnapshotLease", ⟨.Data, "open_snapshot_lease", "OpenSnapshotLeaseRequest", "SnapshotLeaseResponse"⟩, 70, "ReadSnapshotRequest", 74⟩
  | .prepare_read => ⟨"/kasumi.v1.KasumiData/ReadSnapshot", ⟨.Data, "read_snapshot", "ReadSnapshotRequest", "ReadSnapshotResponse"⟩, 74, "ReadSnapshotRequest", 74⟩
  | .prepare_points => ⟨"/kasumi.v1.KasumiData/ReadSnapshotPage", ⟨.Data, "read_snapshot_page", "ReadSnapshotPageRequest", "ReadSnapshotResponse"⟩, 75, "ReadSnapshotRequest", 74⟩
  | .prepare_scan => ⟨"/kasumi.v1.KasumiData/ScanSnapshotPage", ⟨.Data, "scan_snapshot_page", "ScanSnapshotPageRequest", "SnapshotScanPageResponse"⟩, 77, "ReadSnapshotRequest", 74⟩
end Kasumi.SdkRoutes
