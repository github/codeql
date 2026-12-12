/**
 * Provides data flow sources classified by threat model.
 */

private import unified
private import codeql.threatmodels.ThreatModels

/** A modeled data flow source, independent of the current threat model configuration. */
class ThreatModelSource extends DataFlow::Node {
  ThreatModelSource() { Models::isSource(this, _) }

  /** Gets a source kind associated with this node. */
  string getThreatModel() { Models::isSource(this, result) }
}

/**
 * A modeled data flow source enabled in the current threat model configuration.
 *
 * By default, only remote input is enabled. Additional kinds and groups can be
 * enabled or disabled through `threatModelConfiguration` in `codeql/threat-models`.
 * A source with multiple kinds is active if any of its kinds is enabled.
 */
class ActiveThreatModelSource extends ThreatModelSource {
  ActiveThreatModelSource() { currentThreatModel(this.getThreatModel()) }
}
