package com.stateset.embedded;

import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;

import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

import java.io.IOException;
import java.math.BigDecimal;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeSet;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/**
 * The Java binding against the shared semantic corpus.
 *
 * <p>{@code bindings/test-vectors/semantics-v1.json} pins the MEANING of money
 * across every binding: currency scale, the exact decimal a value renders to,
 * the published tax tables, and which inputs must be refused. The Rust test at
 * {@code crates/stateset-embedded/tests/semantics_vectors.rs} keeps that file
 * honest against the engine, so conforming to it means conforming to the engine.
 *
 * <p>This class asserts the categories the Java surface can reach, and declares
 * the ones it cannot. The declaration is enforced: adding a category to the
 * corpus fails this test until someone decides what to do about it. A silent
 * skip would let the corpus grow while coverage quietly stood still.
 * Counterparts: Python ({@code bindings/python/tests/test_semantics_vectors.py}),
 * Node, Go and WASM.
 */
class SemanticsVectorTests {

    /** Tests run from {@code bindings/java/java/}, so the corpus is two levels up. */
    private static final Path CORPUS_PATH =
        Paths.get("..", "..", "test-vectors", "semantics-v1.json");

    /**
     * Categories this binding cannot assert yet, with the reason. Compared
     * against the corpus, so it cannot drift out of date.
     */
    private static final Map<String, String> NOT_REACHABLE = new HashMap<>();
    static {
        NOT_REACHABLE.put("currency_decimals",
            "the Java binding exposes no currency API to read a currency's scale from");
        NOT_REACHABLE.put("canadian_tax_rates",
            "the Java binding exposes no tax API to read the rate table from");
    }

    private static final Set<String> ASSERTED = new HashSet<>(Arrays.asList(
        "rejected_inputs",
        "accepted_inputs",
        "decimal_render",
        "money_scale_enforced"));

    private Commerce commerce;
    private JsonObject corpus;

    @BeforeEach
    void setUp() throws IOException {
        String raw = new String(Files.readAllBytes(CORPUS_PATH), StandardCharsets.UTF_8);
        corpus = JsonParser.parseString(raw).getAsJsonObject();
        assertEquals(1, corpus.get("version").getAsInt(), "corpus version must be 1");
        commerce = new Commerce(":memory:");
    }

    @AfterEach
    void tearDown() {
        commerce.close();
    }

    private List<JsonObject> rows(String category) {
        JsonArray array = corpus.getAsJsonObject("categories")
            .getAsJsonObject(category)
            .getAsJsonArray("rows");
        List<JsonObject> out = new ArrayList<>();
        for (JsonElement row : array) {
            out.add(row.getAsJsonObject());
        }
        return out;
    }

    private String customerId() {
        return commerce.customers().create("vectors@example.com", "V", "Ectors", null).getId();
    }

    /** One order line; the price is written into the JSON exactly as the corpus spells it. */
    private static String line(String sku, int quantity, String unitPrice) {
        return "{\"sku\":\"" + sku + "\",\"name\":\"" + sku + "\",\"quantity\":" + quantity
            + ",\"unit_price\":" + unitPrice + "}";
    }

    private static String items(String... lines) {
        return "[" + String.join(",", lines) + "]";
    }

    @Test
    void everyCorpusCategoryIsEitherAssertedOrDeclaredUnreachable() {
        Set<String> declared = new TreeSet<>(ASSERTED);
        declared.addAll(NOT_REACHABLE.keySet());
        Set<String> present = new TreeSet<>(corpus.getAsJsonObject("categories").keySet());
        assertEquals(declared, present,
            "corpus categories do not match what this binding accounts for"
                + " - assert the new one or declare why not");
    }

    @Test
    void rejectedCurrenciesAreRefusedByOrders() {
        String customer = customerId();
        for (JsonObject row : rows("rejected_inputs")) {
            if (!row.get("kind").getAsString().equals("currency")) {
                continue;
            }
            String value = row.get("value").getAsString();
            StateSetException caught = assertThrows(StateSetException.class,
                () -> commerce.orders().create(customer, "[]", value),
                row.get("id").getAsString() + ": '" + value + "' must be refused, not recorded as a default");
            assertTrue(caught.getMessage().toLowerCase().contains("currency"),
                row.get("id").getAsString() + ": the error should name the field, got " + caught.getMessage());
        }
    }

    @Test
    void rejectedCurrenciesAreRefusedByCarts() {
        for (JsonObject row : rows("rejected_inputs")) {
            if (!row.get("kind").getAsString().equals("currency")) {
                continue;
            }
            String value = row.get("value").getAsString();
            assertThrows(StateSetException.class,
                () -> commerce.carts().create(null, value),
                row.get("id").getAsString() + ": '" + value + "' must be refused, not recorded as a default");
        }
    }

    @Test
    void rejectedUuidsAreRefused() {
        for (JsonObject row : rows("rejected_inputs")) {
            if (!row.get("kind").getAsString().equals("uuid")) {
                continue;
            }
            String value = row.get("value").getAsString();
            assertThrows(StateSetException.class,
                () -> commerce.orders().create(value, "[]", null),
                row.get("id").getAsString() + ": an order for customer '" + value + "' must be refused");
            assertThrows(StateSetException.class,
                () -> commerce.carts().create(value, null),
                row.get("id").getAsString() + ": a cart for customer '" + value
                    + "' must be refused, not turned into a guest cart");
        }
    }

    @Test
    void acceptedCurrenciesStillWorkAndNormalize() {
        String customer = customerId();
        for (JsonObject row : rows("accepted_inputs")) {
            if (!row.get("kind").getAsString().equals("currency")) {
                continue;
            }
            String value = row.get("value").getAsString();
            String want = row.get("normalizes_to").getAsString();
            Order order = commerce.orders().create(customer, items(line("SKU-1", 1, "10.00")), value);
            assertEquals(want, order.getCurrency(), row.get("id").getAsString() + ": order currency");
            Cart cart = commerce.carts().create(null, value);
            assertEquals(want, cart.getCurrency(), row.get("id").getAsString() + ": cart currency");
        }
    }

    @Test
    void aRejectedInputWritesNothing() {
        String customer = customerId();
        long before = commerce.orders().count();
        assertThrows(StateSetException.class, () -> commerce.orders().create(customer, "[]", "EURO"));
        assertEquals(before, commerce.orders().count());
    }

    @Test
    void decimalRenderSumsSurviveTheBoundary() {
        String customer = customerId();
        for (JsonObject row : rows("decimal_render")) {
            if (!row.get("op").getAsString().equals("add") || !row.get("money_scale_ok").getAsBoolean()) {
                // Rows marked arithmetic-only exceed what the currency permits as
                // an amount; the engine refuses them on input, correctly, and the
                // Rust test covers their arithmetic.
                continue;
            }
            JsonArray operands = row.getAsJsonArray("operands");
            List<String> lines = new ArrayList<>();
            BigDecimal want = BigDecimal.ZERO;
            for (int i = 0; i < operands.size(); i++) {
                String operand = operands.get(i).getAsString();
                lines.add(line("SKU-" + i, 1, operand));
                want = want.add(new BigDecimal(operand));
            }
            Order order = commerce.orders().create(customer, items(lines.toArray(new String[0])), null);
            assertNotNull(order.getTotalAmountExact(), row.get("id").getAsString());
            assertEquals(0, want.compareTo(order.getTotalAmountExact()),
                row.get("id").getAsString() + ": total is " + order.getTotalAmountExact() + ", want " + want);
            assertEquals(0, new BigDecimal(row.get("expected").getAsString()).compareTo(order.getTotalAmountExact()),
                row.get("id").getAsString() + ": total is " + order.getTotalAmountExact()
                    + ", corpus says " + row.get("expected").getAsString());
        }
    }

    @Test
    void decimalRenderMultiplicationSurvivesTheBoundary() {
        String customer = customerId();
        for (JsonObject row : rows("decimal_render")) {
            if (!row.get("op").getAsString().equals("mul") || !row.get("money_scale_ok").getAsBoolean()) {
                continue;
            }
            JsonArray operands = row.getAsJsonArray("operands");
            String price = operands.get(0).getAsString();
            int quantity = Integer.parseInt(operands.get(1).getAsString());
            Order order = commerce.orders().create(customer, items(line("SKU-1", quantity, price)), null);
            // Value AND scale: 39.98, not 39.980000000000004 and not 39.9800.
            assertEquals(row.get("expected").getAsString(), order.getTotalAmountExact().toPlainString(),
                row.get("id").getAsString() + ": " + quantity + " x " + price);
        }
    }

    @Test
    void decimalStringPricesAreReadExactly() {
        // The same rows, with each price passed as a JSON string -- the form a
        // caller holding a BigDecimal produces. It used to become a zero price.
        String customer = customerId();
        for (JsonObject row : rows("decimal_render")) {
            if (!row.get("op").getAsString().equals("mul") || !row.get("money_scale_ok").getAsBoolean()) {
                continue;
            }
            JsonArray operands = row.getAsJsonArray("operands");
            String price = "\"" + operands.get(0).getAsString() + "\"";
            int quantity = Integer.parseInt(operands.get(1).getAsString());
            Order order = commerce.orders().create(customer, items(line("SKU-1", quantity, price)), null);
            assertEquals(row.get("expected").getAsString(), order.getTotalAmountExact().toPlainString(),
                row.get("id").getAsString() + ": " + quantity + " x " + price);
        }
    }

    @Test
    void theExactTotalKeepsItsScale() {
        // Scale is part of the contract: 10.00 + 0.50 is "10.50". A double
        // cannot carry that; getTotalAmount() reads back 10.5.
        Order order = commerce.orders().create(customerId(),
            items(line("SKU-1", 1, "\"10.00\""), line("SKU-2", 1, "\"0.50\"")), null);
        assertEquals("10.50", order.getTotalAmountExact().toPlainString());
        assertEquals(10.5, order.getTotalAmount(), 0.0);
    }

    @Test
    void anUnparseablePriceIsRefusedNotZeroed() {
        String customer = customerId();
        long before = commerce.orders().count();
        for (String bad : new String[] {"\"nineteen\"", "\"\"", "true", "{}",
                // Not a decimal spelling BigDecimal accepts, or more digits than the engine
                // holds exactly: refused rather than read as 1999 or silently rounded.
                "\"19_99\"", "\"1.2.3\"", "\"1e\"", "\"1.00000000000000000000000000001\""}) {
            StateSetException caught = assertThrows(StateSetException.class,
                () -> commerce.orders().create(customer, items(line("SKU-1", 1, bad)), null),
                "unit_price " + bad + " must be refused, not recorded as a free line");
            assertTrue(caught.getMessage().contains("unit_price"),
                "the error should name the field, got " + caught.getMessage());
        }
        assertEquals(before, commerce.orders().count());
    }

    @Test
    void moneyScaleIsEnforcedPerCurrency() {
        // Every row runs, in its own currency: the order's currency is what
        // sets the scale, so JPY rows are denominated in JPY.
        String customer = customerId();
        for (JsonObject row : rows("money_scale_enforced")) {
            String id = row.get("id").getAsString();
            String amount = row.get("amount").getAsString();
            String currency = row.get("currency").getAsString();
            String lineItems = items(line("SKU-1", 1, "\"" + amount + "\""));
            if (row.get("must_reject").getAsBoolean()) {
                StateSetException caught = assertThrows(StateSetException.class,
                    () -> commerce.orders().create(customer, lineItems, currency),
                    id + ": " + amount + " " + currency + " must be refused");
                assertTrue(caught.getMessage().contains("decimal places"),
                    id + ": the error should say why, got " + caught.getMessage());
            } else {
                Order order = commerce.orders().create(customer, lineItems, currency);
                assertEquals(currency, order.getCurrency(), id);
                assertEquals(0, new BigDecimal(amount).compareTo(order.getTotalAmountExact()),
                    id + ": total is " + order.getTotalAmountExact() + ", want " + amount);
            }
        }
    }

    @Test
    void anOmittedCurrencyTakesTheStoreDefault() {
        // null is "not given" in Java; it must keep working and take the
        // store's base currency (USD for a fresh store).
        Order order = commerce.orders().create(customerId(), items(line("SKU-1", 1, "1.00")), null);
        assertEquals("USD", order.getCurrency());
        Cart cart = commerce.carts().create(null, null);
        assertEquals("USD", cart.getCurrency());
    }
}
