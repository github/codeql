const a = <div className="x" id='y' {...props} disabled data-n={1 + 2}>
  hello {name} world
  <span>{/* comment */}</span>
  <br />
  <this.Foo.Bar a:b="c" />
  <svg:rect width={w} />
  <ns:a.b />
  <this />
  <>fragment <b>bold</b></>
  {cond ? <A /> : <B x={<C />} />}
  {items.map(i => <li key={i}>{i}</li>)}
</div>;
const b = <a href="x"
  title="multi
line">text</a>;
const c = <A x=<B /> y="&lt;&#x41;&#66;&bogus;&'int';&amp" />;
function f() { return <p>{a}{b}</p>; }
const d = a < b > c;
const e = <A></A>;
