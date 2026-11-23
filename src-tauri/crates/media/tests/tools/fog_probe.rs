use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        println!("usage: fog_probe <Field.ufb> <map> [top]");
        return;
    }
    let path = Path::new(&args[0]);
    let map = &args[1];
    let top: usize = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(10);
    let bytes = std::fs::read(path).expect("read");
    let layout = formats::field::parse(&bytes).expect("layout");
    let slots: Vec<usize> = layout
        .pairs
        .iter()
        .enumerate()
        .filter(|(_, pair)| formats::field::matches(map, pair))
        .map(|(slot, _)| slot)
        .collect();
    println!("{map}: {} pairs", slots.len());

    let mut histogram: std::collections::BTreeMap<u32, usize> = std::collections::BTreeMap::new();
    let mut rows = Vec::new();
    for record in &layout.records {
        for layer in &record.layers {
            if layer.pair < 0 || !slots.contains(&(layer.pair as usize)) {
                continue;
            }
            *histogram.entry(layer.fog).or_default() += 1;
            rows.push(layer);
        }
    }
    println!("{} layers", rows.len());
    let mut ranked: Vec<(&u32, &usize)> = histogram.iter().collect();
    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (fog, count) in ranked.iter().take(top) {
        println!(
            "  {:08x}  r {:3} g {:3} b {:3} w {:3}   {count}",
            fog,
            *fog & 0xff,
            (*fog >> 8) & 0xff,
            (*fog >> 16) & 0xff,
            *fog >> 24
        );
    }
    println!("first {top} layers by z:");
    rows.sort_by(|a, b| {
        a.min[2]
            .partial_cmp(&b.min[2])
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for layer in rows.iter().take(top) {
        println!(
            "  z {:9.1}  x {:9.1}  fog {:08x}  colour {:08x}  flags {:04x}  panel {}",
            layer.min[2], layer.min[0], layer.fog, layer.color, layer.flags, layer.panel
        );
    }
}
