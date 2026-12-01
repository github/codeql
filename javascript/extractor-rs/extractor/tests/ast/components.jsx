@decorator
class Component extends Base {
  @observable state = 1;
  @action.bound
  render({ items, ...props }) {
    const Tag = props.tag;
    return <div className="x" {...props} data-id={1} xlink:href="#a">
      <Tag.Item key="k" disabled />
      {items.map(item => <span>{item}</span>)}
      {/* empty */}
      <>fragment text</>
      <this.Inner />
    </div>;
  }
}
