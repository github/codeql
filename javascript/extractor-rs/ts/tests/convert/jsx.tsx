// Synthetic test input: JSX.
const el = <div id="a" {...props} data-x={1} ns:attr="b" disabled>
    text {expr} {/* comment */}
    <Foo.Bar<T> prop={<span />} />
    <this.Comp />
    <>fragment {...children}</>
</div>;
