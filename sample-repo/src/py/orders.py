"""Order processing logic for the sample shop."""


def validate_order(order):
    """Return True if the order has at least one item."""
    return len(order.get("items", [])) > 0


def total_price(order):
    """Sum the price of every line item in the order."""
    total = 0
    for item in order["items"]:
        total += item["price"] * item["qty"]
    return total


class OrderService:
    """Coordinates validation and pricing for orders."""

    def __init__(self, tax_rate):
        self.tax_rate = tax_rate

    def checkout(self, order):
        if not validate_order(order):
            raise ValueError("empty order")
        subtotal = total_price(order)
        return self.apply_tax(subtotal)

    def apply_tax(self, amount):
        return amount * (1 + self.tax_rate)
