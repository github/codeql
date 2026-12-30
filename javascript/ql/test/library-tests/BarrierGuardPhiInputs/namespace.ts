let outer = SOURCE("cross-ns-blocked");
let outerUnblocked = SOURCE("cross-ns-unblocked");

export namespace Ns {
  export function checkFn() {
    let x = SOURCE("ns-fn");
    if (!BARRIER(x)) {
      x = "safe";
    }
    SINK(x);
  }

  let y = SOURCE("ns-body");
  if (!BARRIER(y)) {
    y = "safe";
  }
  SINK(y);

  let z = SOURCE("ns-unblocked");
  SINK(z); // $ flow=ns-unblocked

  if (!BARRIER(outer)) {
    outer = "safe";
  }
  SINK(outer);
  SINK(outerUnblocked); // $ flow=cross-ns-unblocked
}

declare namespace AmbientOuter {
  namespace Inner {}
  import DirectAlias = Inner;
  namespace User {
    import Alias = Inner;
  }
}
