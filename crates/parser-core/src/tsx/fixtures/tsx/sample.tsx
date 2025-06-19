// Compact TSX Stress Test - Dense feature coverage

interface Props<T extends Record<string, any>> { data: T[]; render: (item: T) => JSX.Element; }
type EventHandler<T> = (e: React.SyntheticEvent<T>) => void;

const App = <T extends { id: string; name?: string }>({ data, render }: Props<T>): JSX.Element => (
  <div className={`app ${theme}`} {...(isAdmin && adminProps)}>
    {data.map(item => <Fragment key={item.id}>{render(item)}</Fragment>)}
    <GenericComponent<User> {...({} as React.ComponentProps<typeof GenericComponent>)} />
    <AsyncComponent<ApiResponse<T>> onLoad={(res: ApiResponse<T>) => setData(res.data)} />
    {condition ? <Conditional<T> data={data as T[]} /> : <Fallback />}
    <input ref={inputRef as React.RefObject<HTMLInputElement>} onChange={handleChange} />
    <button onClick={(e: React.MouseEvent<HTMLButtonElement>) => handle(e.currentTarget)}>
      {loading ? <Spinner size="sm" /> : children}
    </button>
    <CustomButton<'primary' | 'secondary'> variant="primary" as="button" />
  </div>
);

const GenericComponent = <T,>({ children, ...props }: React.PropsWithChildren<{ data?: T }>) => (
  <div {...props}>{children}</div>
);

const AsyncComponent = <T extends any>({ onLoad }: { onLoad: (data: T) => void }) => {
  const [state, setState] = React.useState<T | null>(null);
  return <>{state && <div>{JSON.stringify(state)}</div>}</>;
};

class ClassComponent<T> extends React.Component<{ data: T }, { count: number }> {
  render(): JSX.Element {
    return <div>{this.props.data && this.state.count}</div>;
  }
}

const forwardRefComponent = React.forwardRef<HTMLDivElement, { value: string }>(
  ({ value }, ref) => <div ref={ref}>{value}</div>
);

const memoComponent = React.memo(<T,>({ items }: { items: T[] }) => (
  <ul>{items.map((item, i) => <li key={i}>{String(item)}</li>)}</ul>
));

// Type-only JSX namespace extension
declare global {
  namespace JSX {
    interface IntrinsicElements {
      'custom-element': { prop: string };
    }
  }
}

export default App as <T extends Record<string, any>>(props: Props<T>) => JSX.Element;