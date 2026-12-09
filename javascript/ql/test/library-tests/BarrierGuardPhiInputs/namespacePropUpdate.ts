let cond: boolean;

export namespace NsPropUpdate {
  const obj1: any = {};
  obj1.cmd = SOURCE("ns-prop");
  SINK_EQUAL_CTX(obj1.cmd); // $ equalCtxFlow=ns-prop

  const obj2: any = {};
  obj2.cmd = SOURCE("ns-prop-branch");
  if (cond) {
    obj1.other = 1;
  }
  SINK_EQUAL_CTX(obj2.cmd); // $ equalCtxFlow=ns-prop-branch

  const obj3: any = {};
  obj3.cmd = cond ? SOURCE("ns-prop-ternary") : "safe";
  SINK_EQUAL_CTX(obj3.cmd); // $ equalCtxFlow=ns-prop-ternary
}
