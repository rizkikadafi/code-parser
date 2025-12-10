// Package models provides data models for the application
package models

import (
	"database/sql"
	"fmt"
	"time"

	"golang.org/x/crypto/bcrypt"
)

// User represents a user in the system with JSON tags
type User struct {
	ID        int       `json:"id" db:"id"`
	Username  string    `json:"username" db:"username"`
	Email     string    `json:"email" db:"email" validate:"email"`
	Password  string    `json:"-" db:"password"`
	CreatedAt time.Time `json:"created_at" db:"created_at"`
	UpdatedAt time.Time `json:"updated_at" db:"updated_at"`
}

// Role represents a user role
type Role struct {
	ID   int
	Name string
}

// UserService defines operations for user management
type UserService interface {
	GetUser(id int) (*User, error)
	CreateUser(user *User) error
	UpdateUser(user *User) error
	DeleteUser(id int) error
	ListUsers() ([]*User, error)
}

// userServiceImpl implements UserService
type userServiceImpl struct {
	db *sql.DB
}

// Status represents the user status
type Status string

// User status constants
const (
	StatusActive   Status = "active"
	StatusInactive Status = "inactive"
	StatusBanned   Status = "banned"
)

// Configuration constants
const (
	MaxLoginAttempts = 5
	SessionTimeout   = 3600
	DefaultPageSize  = 20
)

// Global variables
var (
	ErrUserNotFound       = fmt.Errorf("user not found")
	ErrInvalidCredentials = fmt.Errorf("invalid credentials")
	ErrDuplicateEmail     = fmt.Errorf("email already exists")
)

var defaultDB *sql.DB

// NewUser creates a new User instance
func NewUser(username, email string) *User {
	return &User{
		Username:  username,
		Email:     email,
		CreatedAt: time.Now(),
		UpdatedAt: time.Now(),
	}
}

// NewUserService creates a new UserService implementation
func NewUserService(db *sql.DB) UserService {
	return &userServiceImpl{db: db}
}

// GetID returns the user's ID
func (u *User) GetID() int {
	return u.ID
}

// SetPassword hashes and sets the user's password
func (u *User) SetPassword(password string) error {
	hashed, err := bcrypt.GenerateFromPassword([]byte(password), bcrypt.DefaultCost)
	if err != nil {
		return err
	}
	u.Password = string(hashed)
	return nil
}

// ValidatePassword checks if the provided password matches
func (u *User) ValidatePassword(password string) bool {
	err := bcrypt.CompareHashAndPassword([]byte(u.Password), []byte(password))
	return err == nil
}

// FullName returns the user's full name
func (u User) FullName() string {
	return u.Username
}

// IsActive checks if the user is active
func (u *User) IsActive() bool {
	return true // Simplified for example
}

// GetUser retrieves a user by ID
func (s *userServiceImpl) GetUser(id int) (*User, error) {
	user := &User{}
	err := s.db.QueryRow("SELECT id, username, email FROM users WHERE id = $1", id).
		Scan(&user.ID, &user.Username, &user.Email)
	if err != nil {
		if err == sql.ErrNoRows {
			return nil, ErrUserNotFound
		}
		return nil, err
	}
	return user, nil
}

// CreateUser creates a new user
func (s *userServiceImpl) CreateUser(user *User) error {
	query := `INSERT INTO users (username, email, password, created_at, updated_at)
              VALUES ($1, $2, $3, $4, $5) RETURNING id`
	err := s.db.QueryRow(query, user.Username, user.Email, user.Password,
		user.CreatedAt, user.UpdatedAt).Scan(&user.ID)
	return err
}

// UpdateUser updates an existing user
func (s *userServiceImpl) UpdateUser(user *User) error {
	query := `UPDATE users SET username = $1, email = $2, updated_at = $3
              WHERE id = $4`
	_, err := s.db.Exec(query, user.Username, user.Email, time.Now(), user.ID)
	return err
}

// DeleteUser deletes a user by ID
func (s *userServiceImpl) DeleteUser(id int) error {
	query := "DELETE FROM users WHERE id = $1"
	_, err := s.db.Exec(query, id)
	return err
}

// ListUsers retrieves all users
func (s *userServiceImpl) ListUsers() ([]*User, error) {
	rows, err := s.db.Query("SELECT id, username, email FROM users")
	if err != nil {
		return nil, err
	}
	defer rows.Close()

	var users []*User
	for rows.Next() {
		user := &User{}
		if err := rows.Scan(&user.ID, &user.Username, &user.Email); err != nil {
			return nil, err
		}
		users = append(users, user)
	}
	return users, rows.Err()
}

// Helper functions

// hashPassword hashes a password using bcrypt
func hashPassword(password string) (string, error) {
	bytes, err := bcrypt.GenerateFromPassword([]byte(password), 14)
	return string(bytes), err
}

// checkPasswordHash compares a password with its hash
func checkPasswordHash(password, hash string) bool {
	err := bcrypt.CompareHashAndPassword([]byte(hash), []byte(password))
	return err == nil
}

// validateEmail validates an email address format
func validateEmail(email string) bool {
	// Simplified validation
	return len(email) > 0
}

// Type aliases
type UserID int
type EmailAddress string
type Timestamp time.Time

// Complex types
type UserPreferences map[string]interface{}
type UserList []User
type UserMap map[int]*User

// Embedded types example
// AdminUser embeds User and adds admin-specific fields
type AdminUser struct {
	User                 // Embedded User type
	Permissions []string `json:"permissions"`
	Level       int      `json:"level"`
}

// Profile has multiple embedded types
type Profile struct {
	User
	Role
	Bio string `json:"bio"`
}

// Go 1.18+ Generics examples

// Stack is a generic stack data structure
type Stack[T any] struct {
	items []T
}

// Push adds an item to the stack
func (s *Stack[T]) Push(item T) {
	s.items = append(s.items, item)
}

// Pop removes and returns the top item
func (s *Stack[T]) Pop() (result T, ok bool) {
	if len(s.items) == 0 {
		return result, false
	}
	result = s.items[len(s.items)-1]
	s.items = s.items[:len(s.items)-1]
	return result, true
}

// Map transforms a slice using a function
func Map[T, U any](slice []T, f func(T) U) []U {
	result := make([]U, len(slice))
	for i, v := range slice {
		result[i] = f(v)
	}
	return result
}

// Filter returns elements that satisfy the predicate
func Filter[T any](slice []T, pred func(T) bool) []T {
	var result []T
	for _, v := range slice {
		if pred(v) {
			result = append(result, v)
		}
	}
	return result
}

// Pair represents a generic key-value pair
type Pair[K comparable, V any] struct {
	Key   K `json:"key"`
	Value V `json:"value"`
}

// Cache is a generic cache with comparable keys
type Cache[K comparable, V any] interface {
	Get(key K) (V, bool)
	Set(key K, value V)
	Delete(key K)
}

// Functions with named return values
// Divide performs division with named returns
func Divide(a, b float64) (result float64, err error) {
	if b == 0 {
		err = fmt.Errorf("division by zero")
		return
	}
	result = a / b
	return
}

// ParseUser parses user data with multiple named returns
func ParseUser(data string) (user *User, valid bool, err error) {
	if data == "" {
		return nil, false, fmt.Errorf("empty data")
	}
	user = &User{Username: data}
	valid = true
	return
}

// Variadic functions
// Sum adds multiple integers
func Sum(numbers ...int) int {
	total := 0
	for _, n := range numbers {
		total += n
	}
	return total
}

// FormatLog formats log messages with variadic args
func FormatLog(level string, format string, args ...interface{}) string {
	msg := fmt.Sprintf(format, args...)
	return fmt.Sprintf("[%s] %s", level, msg)
}

// Complex function with multiple parameter styles
func ProcessUsers(ctx interface{}, ids []int, limit int, options ...string) (users []*User, count int, err error) {
	users = make([]*User, 0, limit)
	count = len(ids)
	return
}

// Generic interface with type constraints
type Ordered interface {
	~int | ~int8 | ~int16 | ~int32 | ~int64 |
		~uint | ~uint8 | ~uint16 | ~uint32 | ~uint64 |
		~float32 | ~float64 | ~string
}

// Min returns the minimum of two ordered values
func Min[T Ordered](a, b T) T {
	if a < b {
		return a
	}
	return b
}

// Max returns the maximum of two ordered values
func Max[T Ordered](a, b T) T {
	if a > b {
		return a
	}
	return b
}

// Generic type with multiple constraints
type ComparableCache[K comparable, V Ordered] struct {
	data map[K]V
}

// Set stores a value in the cache
func (c *ComparableCache[K, V]) Set(key K, value V) {
	if c.data == nil {
		c.data = make(map[K]V)
	}
	c.data[key] = value
}

// Interface with embedded interfaces
type ReadWriteCloser interface {
	Read(p []byte) (n int, err error)
	Write(p []byte) (n int, err error)
	Close() error
}

// Advanced interface with generics
type Repository[T any] interface {
	Find(id int) (T, error)
	FindAll() ([]T, error)
	Save(entity T) error
	Delete(id int) error
}

// Reference examples for testing
// These demonstrate function calls, method calls, and struct instantiations

// ExampleUsage demonstrates various reference types
func ExampleUsage() {
	// Function calls
	fmt.Println("Starting example")
	password := "secret"
	hashed, err := hashPassword(password)
	if err != nil {
		fmt.Printf("Error: %v\n", err)
		return
	}

	// Struct instantiation
	user := User{
		Username: "testuser",
		Email:    "test@example.com",
		Password: hashed,
	}

	// Method calls
	id := user.GetID()
	fullName := user.FullName()
	isActive := user.IsActive()

	// More function calls
	fmt.Printf("User ID: %d, Name: %s, Active: %v\n", id, fullName, isActive)

	// Nested struct instantiation
	admin := AdminUser{
		User:        user,
		Permissions: []string{"read", "write"},
		Level:       10,
	}

	// Method call on nested struct
	adminName := admin.FullName()
	fmt.Println(adminName)

	// Multiple function calls in sequence
	valid := validateEmail(user.Email)
	if valid {
		fmt.Println("Email is valid")
	}

	// Variable references
	count := MaxLoginAttempts
	timeout := SessionTimeout
	fmt.Printf("Config: attempts=%d, timeout=%d\n", count, timeout)
}

// ServiceExample demonstrates service method calls
func ServiceExample(db *sql.DB) {
	// Function call to create service
	service := NewUserService(db)

	// Method calls on service
	user, err := service.GetUser(1)
	if err != nil {
		fmt.Printf("Error: %v\n", err)
		return
	}

	// More method calls
	users, err := service.ListUsers()
	if err != nil {
		fmt.Printf("Error: %v\n", err)
		return
	}

	fmt.Printf("Found %d users\n", len(users))

	// Create new user with function call
	newUser := NewUser("alice", "alice@example.com")
	err = service.CreateUser(newUser)
	if err != nil {
		fmt.Printf("Error: %v\n", err)
		return
	}
}
