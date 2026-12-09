import javascript

private class TicketReceiver extends DataFlow::SourceNode {
  TicketReceiver() {
    this = any(DataFlow::ClassNode cls | cls.getName() = "Ticket").getAReceiverNode()
  }

  override DataFlow::SourceNode track(DataFlow::TypeTracker t2, DataFlow::TypeTracker t) {
    result = super.track(t2, t)
    or
    t2.start() and t = t2 and result = DataFlow::globalVarRef("fromSourceTrack")
  }
}

private class StartingTracker extends DataFlow::TypeTracker {
  StartingTracker() { this.start() }

  override DataFlow::TypeTracker step(DataFlow::SourceNode pred, DataFlow::SourceNode succ) {
    result = super.step(pred, succ)
    or
    pred = any(DataFlow::ClassNode cls | cls.getName() = "Badge").getAReceiverNode() and
    succ = DataFlow::globalVarRef("fromTrackerStep") and
    result = this
  }
}

from DataFlow::ClassNode cls, string name
where
  name = ["fromSourceTrack", "fromTrackerStep", "unrelatedReference"] and
  cls.getAnInstanceReference() = DataFlow::globalVarRef(name)
select cls.getName(), name
