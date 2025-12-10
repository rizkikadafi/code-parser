package references

import (
	"fmt"
	"net/http"
)

// Test fixture for Go reference tracking
// Contains examples of all reference types:
// - Function calls
// - Method calls
// - Struct instantiations
// - Variable references
// - Type references

// Person represents a person with basic information
type Person struct {
	Name string
	Age  int
}

// User represents a user with profile
type User struct {
	ID      int
	Profile Profile
}

// Profile represents user profile information
type Profile struct {
	Name string
	Bio  string
}

// GetName returns the person's name
func (p Person) GetName() string {
	return p.Name
}

// GetEmail returns a formatted email
func (p Person) GetEmail() string {
	return fmt.Sprintf("%s@example.com", p.Name)
}

// Save saves the person (pointer receiver)
func (p *Person) Save() error {
	fmt.Println("Saving person:", p.Name)
	return nil
}

// Function call examples
func functionCallExamples() {
	// Simple function call
	fmt.Println("Hello, World!")

	// Package-qualified function call
	http.ListenAndServe(":8080", nil)

	// Multiple function calls
	fmt.Printf("Name: %s\n", "Alice")
	fmt.Printf("Age: %d\n", 30)

	// Nested function calls
	fmt.Println(fmt.Sprintf("Nested: %s", "value"))
}

// Method call examples
func methodCallExamples() {
	// Simple method call
	person := Person{Name: "Alice", Age: 30}
	name := person.GetName()
	fmt.Println(name)

	// Method call with result used
	email := person.GetEmail()
	fmt.Printf("Email: %s\n", email)

	// Chained method calls
	user := User{ID: 1, Profile: Profile{Name: "Bob"}}
	profileName := user.Profile.GetName()
	fmt.Println(profileName)

	// Pointer method call
	p := &Person{Name: "Carol", Age: 25}
	p.Save()
}

// Struct instantiation examples
func structInstantiationExamples() {
	// Basic struct instantiation with field names
	person := Person{Name: "Alice", Age: 30}
	fmt.Println(person)

	// Empty struct initialization
	config := Profile{}
	fmt.Println(config)

	// Nested struct instantiation
	user := User{
		ID:      1,
		Profile: Profile{Name: "Bob", Bio: "Developer"},
	}
	fmt.Println(user)

	// Pointer struct instantiation
	personPtr := &Person{Name: "Carol", Age: 25}
	personPtr.Save()

	// Multiple instantiations
	p1 := Person{Name: "Dave"}
	p2 := Person{Name: "Eve"}
	fmt.Println(p1, p2)
}

// Variable and constant reference examples
func variableReferenceExamples() {
	// Variable references in expressions
	count := 10
	result := count + 1
	fmt.Println(result)

	// Multiple references to same variable
	total := count * 2
	average := total / count
	fmt.Println(average)

	// Constant reference
	const StatusActive = 1
	status := StatusActive
	if status == StatusActive {
		fmt.Println("Active")
	}

	// Variable in function call
	fmt.Println(count)
	fmt.Printf("Count: %d\n", count)
}

// Type reference examples
func typeReferenceExamples() {
	// Type reference in variable declaration
	var user User
	var person Person
	fmt.Println(user, person)

	// Type conversion
	count := 10
	value := int64(count)
	str := string(value)
	fmt.Println(str)

	// Type assertion
	var i interface{} = "hello"
	s := i.(string)
	fmt.Println(s)

	// Type in function parameter
	processPerson := func(p Person) {
		fmt.Println(p.Name)
	}
	processPerson(Person{Name: "Test"})

	// Type in return value
	createPerson := func() Person {
		return Person{Name: "Created"}
	}
	newPerson := createPerson()
	fmt.Println(newPerson)
}

// Complex example with multiple reference types
func complexExample() {
	// Mix of function calls, method calls, struct instantiation, variable refs, and type refs
	person := Person{Name: "Alice", Age: 30}
	name := person.GetName()

	if name == "Alice" {
		fmt.Printf("Hello, %s!\n", name)
		person.Save()
	}

	var users []User
	users = append(users, User{ID: 1, Profile: Profile{Name: name}})

	for _, user := range users {
		email := fmt.Sprintf("%s@example.com", user.Profile.Name)
		fmt.Println(email)
	}
}
