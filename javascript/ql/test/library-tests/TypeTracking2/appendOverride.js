class Parcel {
  idle() {}
}

function checkRedirectedStore() {
  const parcel = { original: seedAppend() };
  inspectAppend(parcel.redirected); // $ redirected
  inspectAppend(parcel.original);
  inspectAppend({ redirected: unrelated() }.redirected);
}
