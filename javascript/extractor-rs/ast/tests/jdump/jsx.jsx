// Synthetic input for the loader tests.
const el = (
  <ns:div className="a" {...props} data-x={1}>
    text &amp; more
    {/* empty */}
    <this.Comp.Inner a />
    <>{items.map((i) => <li key={i}>{i}</li>)}</>
  </ns:div>
);
