# StateSet Embedded Commerce — Kotlin / JVM Bindings

JNI bindings for the [StateSet iCommerce](https://github.com/stateset/stateset-icommerce)
embedded commerce engine (`stateset-kotlin`).

Run orders, inventory, customers, products, carts/checkout, payments, returns,
subscriptions, promotions, and finance directly inside your Kotlin/JVM process against a
single SQLite database file with exact decimal money arithmetic.

## Building from Source

1. Build the native JNI library (`libstateset_kotlin.so` / `.dylib` / `.dll`):

```bash
cargo build --release -p stateset-kotlin
```

2. Build and test the Kotlin Gradle module:

```bash
cd bindings/kotlin/kotlin
./gradlew build test
```

## Quick Start

```kotlin
import com.stateset.embedded.StateSetCommerce

StateSetCommerce("./store.db").use { commerce ->
    val customer = commerce.customers.create(
        email = "ada@example.com",
        firstName = "Ada",
        lastName = "Lovelace"
    )
    println("Created customer: ${customer.id}")
}
```

See [docs/src/api/kotlin.md](../../docs/src/api/kotlin.md) and
[examples/kotlin/BasicUsage.kt](../../examples/kotlin/BasicUsage.kt) for full API
documentation and runnable examples.

## License

MIT OR Apache-2.0
