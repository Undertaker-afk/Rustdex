package inventory

// Item represents a product in stock.
type Item struct {
	SKU   string
	Count int
}

// Warehouse holds inventory items.
type Warehouse struct {
	items map[string]Item
}

func NewWarehouse() *Warehouse {
	return &Warehouse{items: make(map[string]Item)}
}

func (w *Warehouse) Add(sku string, count int) {
	w.items[sku] = Item{SKU: sku, Count: count}
}

func (w *Warehouse) Total() int {
	return countAll(w.items)
}

func countAll(items map[string]Item) int {
	total := 0
	for _, it := range items {
		total += it.Count
	}
	return total
}
