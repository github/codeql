const el = <div className="a" {...props} data-x={x && y}>
  text {value} <ns:tag attr /> <A.B.C>{cond ? <span /> : null}</A.B.C>
  <>{list.map(i => <li key={i}>{i}</li>)}</>
  {/* comment */}
</div>;
