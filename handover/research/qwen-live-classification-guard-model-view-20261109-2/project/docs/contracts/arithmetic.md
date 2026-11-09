<!-- qboot:doc layer=contracts version=1 -->
# Arithmetic contract

## Interface
```rust
pub fn add(a: i32, b: i32) -> i32;
```

## Behaviour
Return the exact mathematical sum when it fits in i32. When the sum is outside that range, panic if Rust overflow checks are enabled and wrap if they are disabled. The function is stateless, performs no I/O and returns no error value. No additional public function is required. [R-CON-001]
