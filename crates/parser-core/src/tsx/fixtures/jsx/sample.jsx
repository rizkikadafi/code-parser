// Compact JSX Stress Test - Dense feature coverage

const App = ({ data, render, theme, isAdmin, adminProps, condition, loading, children }) => (
    <div className={`app ${theme} ${isAdmin ? 'admin' : ''}`} {...(isAdmin && adminProps)} data-testid="app">
      {data.map(item => <Fragment key={item.id || Math.random()}>{render?.(item) || <span>{item.name}</span>}</Fragment>)}
      <GenericComponent {...spreadProps} onEvent={(e) => handleEvent(e, item)} />
      <AsyncComponent onLoad={(res) => setData(res.data)} timeout={5000} />
      {condition ? <Conditional data={data} /> : loading ? <Spinner size="lg" /> : <Fallback message="No data" />}
      <input ref={inputRef} onChange={(e) => handleChange(e.target.value)} placeholder="Enter text..." />
      <button 
        onClick={(e) => handle(e.currentTarget, { timestamp: Date.now() })}
        onMouseEnter={() => setHover(true)}
        disabled={loading || !data?.length}
      >
        {loading ? <Spinner size="sm" /> : children || "Default"}
      </button>
      <CustomButton variant="primary" as={buttonAs || "button"} {...customProps} />
      <select onChange={(e) => onSelect?.(e.target.value, e.target.options[e.target.selectedIndex])}>
        {options.map(opt => <option key={opt.value} value={opt.value}>{opt.label}</option>)}
      </select>
    </div>
  );
  
  const GenericComponent = ({ children, data, className, style, ...props }) => (
    <div className={`generic ${className || ''}`} style={{...defaultStyle, ...style}} {...props}>
      {children}
      {data && <pre>{JSON.stringify(data, null, 2)}</pre>}
    </div>
  );
  
  const AsyncComponent = ({ onLoad, timeout = 3000 }) => {
    const [state, setState] = useState(null);
    const [error, setError] = useState(null);
    
    useEffect(() => {
      const timer = setTimeout(() => setError("Timeout"), timeout);
      return () => clearTimeout(timer);
    }, [timeout]);
    
    return (
      <>
        {state && <div data-loaded="true">{JSON.stringify(state)}</div>}
        {error && <div className="error" role="alert">{error}</div>}
      </>
    );
  };
  
  class ClassComponent extends Component {
    state = { count: 0, items: [] };
    
    render() {
      const { data, children, ...props } = this.props;
      return (
        <div {...props} onClick={() => this.setState(prev => ({ count: prev.count + 1 }))}>
          <span>{data?.title || "No title"}</span>
          <small>Count: {this.state.count}</small>
          {children}
          {this.state.items.map((item, i) => 
            <div key={item.id || i} className={i % 2 ? 'odd' : 'even'}>
              {typeof item === 'string' ? item : item.name}
            </div>
          )}
        </div>
      );
    }
  }
  
  const ComplexComponent = ({ 
    users, 
    onUserClick, 
    renderUser = (user) => <span>{user.name}</span>,
    theme = "light",
    ...rest 
  }) => (
    <article className={`complex-component theme-${theme}`} {...rest}>
      <header>
        <h1>Users ({users?.length || 0})</h1>
        {users?.length > 10 && <span className="badge">Many users</span>}
      </header>
      <main>
        {users?.length ? (
          users
            .filter(user => user.active)
            .sort((a, b) => a.name.localeCompare(b.name))
            .map(user => (
              <div 
                key={user.id} 
                className={`user ${user.isPremium ? 'premium' : 'basic'}`}
                onClick={(e) => {
                  e.preventDefault();
                  onUserClick?.(user, e);
                }}
                onKeyDown={(e) => e.key === 'Enter' && onUserClick?.(user, e)}
                tabIndex={0}
                role="button"
                aria-label={`User ${user.name}`}
              >
                {renderUser(user)}
                {user.avatar && <img src={user.avatar} alt={`${user.name} avatar`} loading="lazy" />}
                {user.badges?.map(badge => 
                  <span key={badge} className={`badge badge-${badge.toLowerCase()}`}>{badge}</span>
                )}
              </div>
            ))
        ) : (
          <p className="empty-state">No active users found</p>
        )}
      </main>
      <footer>
        <button onClick={() => window.print()}>Print</button>
        <a href="/export" download="users.json">Export</a>
      </footer>
    </article>
  );
  
  const ConditionalMadness = ({ user, permissions, showAdvanced }) => (
    <div>
      {user ? (
        user.isAdmin ? (
          <AdminPanel>
            {permissions?.includes('write') && <WriteButton />}
            {permissions?.includes('delete') && <DeleteButton />}
            {showAdvanced && (
              <AdvancedOptions>
                {permissions?.map(perm => 
                  <Permission key={perm} name={perm} active={user.permissions?.includes(perm)} />
                )}
              </AdvancedOptions>
            )}
          </AdminPanel>
        ) : (
          <UserPanel premium={user.isPremium}>
            {user.isPremium ? <PremiumFeatures /> : <BasicFeatures />}
            {user.subscriptionEnd && new Date(user.subscriptionEnd) < new Date() && <RenewalNotice />}
          </UserPanel>
        )
      ) : (
        <LoginForm onSubmit={(data) => login(data)} />
      )}
    </div>
  );
  
  const FormComponent = ({ onSubmit, initialData = {}, validation = {} }) => {
    const [formData, setFormData] = useState(initialData);
    const [errors, setErrors] = useState({});
    
    return (
      <form 
        onSubmit={(e) => {
          e.preventDefault();
          const formErrors = Object.keys(validation).reduce((acc, key) => {
            const error = validation[key](formData[key]);
            if (error) acc[key] = error;
            return acc;
          }, {});
          
          if (Object.keys(formErrors).length) {
            setErrors(formErrors);
          } else {
            onSubmit?.(formData);
          }
        }}
        noValidate
      >
        {Object.entries(formData).map(([key, value]) => (
          <div key={key} className="field">
            <label htmlFor={key}>{key.charAt(0).toUpperCase() + key.slice(1)}</label>
            <input
              id={key}
              name={key}
              value={value || ''}
              onChange={(e) => setFormData(prev => ({ ...prev, [key]: e.target.value }))}
              className={errors[key] ? 'error' : ''}
              aria-describedby={errors[key] ? `${key}-error` : undefined}
            />
            {errors[key] && <span id={`${key}-error`} className="error-text">{errors[key]}</span>}
          </div>
        ))}
        <button type="submit">Submit</button>
      </form>
    );
  };
  
  export { App, GenericComponent, AsyncComponent, ClassComponent, ComplexComponent, ConditionalMadness, FormComponent };