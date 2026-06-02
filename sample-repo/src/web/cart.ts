// Shopping cart utilities (TypeScript).

export interface LineItem {
  price: number;
  qty: number;
}

export function lineTotal(item: LineItem): number {
  return item.price * item.qty;
}

export class Cart {
  private items: LineItem[] = [];

  add(item: LineItem): void {
    this.items.push(item);
  }

  subtotal(): number {
    let sum = 0;
    for (const item of this.items) {
      sum += lineTotal(item);
    }
    return sum;
  }

  checkout(taxRate: number): number {
    const base = this.subtotal();
    return base * (1 + taxRate);
  }
}
