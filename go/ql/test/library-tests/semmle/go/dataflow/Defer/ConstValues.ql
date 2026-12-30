import go

from DataFlow::CallNode c
where c.getTarget().getName() = "takeDeferConstFloat"
select c.getArgument(0).getFloatValue(), c.getArgument(1).getStringValue(),
  c.getArgument(2).getBoolValue(), c.getArgument(3).getIntValue()
