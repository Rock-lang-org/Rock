use crate::support::*;

/// Keys and values that print their id when dropped. `TrackedKey` hashes to
/// its `id`, so tests choose collisions and probe orders explicitly.
const TRACKED: &str = r#"
struct TrackedKey
    < id: I64
    < drop_id: I64

impl Eq for TrackedKey

impl PartialEq TrackedKey for TrackedKey
    @== = other -> self.id == (*other).id
    @!= = other -> self.id != (*other).id

impl Hash for TrackedKey
    @hash = -> (*self).id

impl Drop for TrackedKey
    ~@drop = ->
        self.drop_id.println!
        return

struct TrackedValue
    < id: I64

impl Drop for TrackedValue
    ~@drop = ->
        self.id.println!
        return

key = id -> TrackedKey
    id: id
    drop_id: 100 + id

value = id -> TrackedValue
    id: id
"#;

fn run_lines(source: &str) -> Vec<String> {
    compile_and_run(source)
        .trim()
        .lines()
        .map(str::to_string)
        .collect()
}

fn run_tracked(main: &str) -> Vec<String> {
    run_lines(&format!("{TRACKED}\n{main}"))
}

fn sorted_ids(lines: &[String]) -> Vec<i64> {
    let mut ids: Vec<i64> = lines.iter().map(|line| line.parse().unwrap()).collect();
    ids.sort();
    ids
}

#[test]
fn test_hash_trait_scalar_and_str() {
    let output = compile_and_run(
        r#"
main = ->
    42.hash! .println!
    (-42).hash! .println!
    true.hash! .println!
    false.hash! .println!
    'A'.hash! .println!
    "abc".hash! .println!
    "abc".hash! .println!
    "abd".hash! .println!
    ((String::from "abc").hash! == "abc".hash!).println!
    (7 as U8).hash! .println!
    (7 as U64).hash! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines[0], "42");
    assert_eq!(lines[1], "-42");
    assert_eq!(lines[2], "1");
    assert_eq!(lines[3], "0");
    assert_eq!(lines[4], "65");
    assert_eq!(lines[5], lines[6]);
    assert_ne!(lines[5], lines[7]);
    assert_eq!(lines[8], "true");
    assert_eq!(lines[9], "7");
    assert_eq!(lines[10], "7");
}

#[test]
fn test_hash_map_insert_get_len_and_contains() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.len! .println!
    map.is_empty! .println!
    map.insert 10, 100
    map.insert 20, 200
    map.len! .println!
    map.is_empty! .println!
    ten = 10
    twenty = 20
    thirty = 30
    map.contains_key &ten .println!
    map.contains_key &thirty .println!

    match (map.get &ten)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    match (map.get &twenty)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    match (map.get &thirty)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(
        lines,
        vec!["0", "true", "2", "false", "true", "false", "100", "200", "-1"],
    );
}

#[test]
fn test_hash_map_lookups_on_an_empty_map() {
    let output = compile_and_run(
        r#"
main = ->
    mut map: HashMap I64, I64 = HashMap::new!
    one = 1
    map.get &one .is_none! .println!
    map.contains_key &one .println!
    map.remove &one .println!
    map.capacity! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["true", "false", "None", "0"]);
}

#[test]
fn test_hash_map_insert_returns_the_replaced_value() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert 1, 10 .println!
    map.insert 1, 99 .println!
    map.len! .println!
    one = 1
    map.get &one .map (val -> *val) .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["None", "Some(10)", "1", "Some(99)"]);
}

#[test]
fn test_hash_map_get_mut_and_get_key_value() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert 1, (String::from "one")
    one = 1
    match map.get_mut &one
        Option::Some text => text.push_str "!"
        Option::None => ()
    match map.get_key_value &one
        Option::Some pair => %println *pair.0, " ", *pair.1
        Option::None => "missing".println!
    two = 2
    map.get_mut &two .is_none! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["1 one!", "true"]);
}

#[test]
fn test_hash_map_get_or_insert_counts_words() {
    let output = compile_and_run(
        r#"
main = ->
    mut counts = HashMap::new!
    for word in ["red", "blue", "red", "green", "red", "blue"]
        count = counts.get_or_insert word, 0
        *count = *count + 1
    mut built = 0
    for word in ["red", "teal"]
        made = counts.get_or_insert_with word, (->
            built = built + 1
            100)
        *made = *made + 1
    red = "red"
    blue = "blue"
    green = "green"
    teal = "teal"
    %println (counts.get &red .map (c -> *c)), " ", (counts.get &blue .map (c -> *c))
    %println (counts.get &green .map (c -> *c)), " ", (counts.get &teal .map (c -> *c))
    %println counts.len!, " ", built
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["Some(4) Some(2)", "Some(1) Some(101)", "4 1"]);
}

#[test]
fn test_hash_map_remove_and_reinsert() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    for i in 0..10
        map.insert i, i * 10
    three = 3
    map.remove &three .println!
    map.remove &three .println!
    map.contains_key &three .println!
    map.len! .println!
    map.insert 3, 33 .println!
    map.get &three .map (val -> *val) .println!
    seven = 7
    match map.remove_entry &seven
        Option::Some entry => %println entry.0, " ", entry.1
        Option::None => "missing".println!
    map.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(
        lines,
        vec!["Some(30)", "None", "false", "9", "None", "Some(33)", "7 70", "9"],
    );
}

#[test]
fn test_hash_map_handles_collisions_and_growth() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert 1, 10
    map.insert 9, 90
    map.insert 17, 170
    map.insert 25, 250
    map.insert 33, 330
    map.insert 41, 410
    map.insert 49, 490

    map.len! .println!
    one = 1
    nine = 9
    forty_nine = 49

    match (map.get &one)
        Option::Some val => *val .println!
        Option::None => -1 .println!
    match (map.get &nine)
        Option::Some val => *val .println!
        Option::None => -1 .println!
    match (map.get &forty_nine)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["7", "10", "90", "490"]);
}

#[test]
fn test_hash_map_distinguishes_unequal_keys_with_same_hash() {
    let output = compile_and_run(
        r#"
struct BadKey
    < id: I64

impl Eq for BadKey

impl PartialEq BadKey for BadKey
    @== = other -> self.id == (*other).id
    @!= = other -> self.id != (*other).id

impl Hash for BadKey
    @hash = -> 1

bad = id -> BadKey
    id: id

main = ->
    mut map = HashMap::new!
    for id in 0..20
        map.insert (bad id), id * 10
    map.len! .println!
    map.get &(bad 1) .map (val -> *val) .println!
    map.get &(bad 19) .map (val -> *val) .println!
    map.get &(bad 20) .map (val -> *val) .println!

    // Removing from the middle of one long probe run must keep the entries
    // behind it reachable.
    for id in 0..10
        map.remove &(bad (id * 2))
    map.len! .println!
    map.get &(bad 19) .map (val -> *val) .println!
    map.get &(bad 4) .map (val -> *val) .println!
    map.insert (bad 4), 44 .println!
    map.get &(bad 4) .map (val -> *val) .println!
    map.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(
        lines,
        vec!["20", "Some(10)", "Some(190)", "None", "10", "Some(190)", "None", "None", "Some(44)", "11"],
    );
}

#[test]
fn test_hash_map_many_inserts_and_removes_stay_consistent() {
    // Churn through far more keys than the table ever holds at once, so
    // tombstones accumulate and in-place rehashes run, then check every key.
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    mut errors = 0
    for i in 0..3000
        map.insert i, i * 2
        if i >= 50
            old = i - 50
            if (map.remove &old .unwrap_or -1) != old * 2
                errors = errors + 1
    map.len! .println!
    for i in 0..3000
        expected = if i >= 2950 then i * 2 else -1
        if (map.get &i .map (val -> *val) .unwrap_or -1) != expected
            errors = errors + 1
    errors.println!
    (map.capacity! < 200).println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["50", "0", "true"]);
}

#[test]
fn test_hash_map_grows_to_many_entries() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    for i in 0..20000
        map.insert (i * 1024), i
    mut sum = 0
    for i in 0..20000
        key = i * 1024
        match map.get &key
            Option::Some val => sum = sum + *val
            Option::None => sum = sum - 1000000
    %println map.len!, " ", sum
    0
"#,
    );

    assert_eq!(output.trim(), "20000 199990000");
}

#[test]
fn test_hash_map_capacity_reserve_and_shrink() {
    let output = compile_and_run(
        r#"
main = ->
    mut map: HashMap I64, I64 = HashMap::with_capacity 100
    (map.capacity! >= 100).println!
    before = map.capacity!
    for i in 0..100
        map.insert i, i
    (map.capacity! == before).println!
    map.reserve 1000
    (map.capacity! >= 1100).println!
    map.retain (pair -> *pair.0 < 10)
    map.shrink_to_fit!
    %println map.len!, " ", (map.capacity! >= 10), " ", (map.capacity! < 100)
    five = 5
    map.get &five .map (val -> *val) .println!
    map.clear!
    %println map.len!, " ", (map.capacity! >= 10)
    map.shrink_to_fit!
    map.capacity! .println!
    map.insert 1, 1
    map.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(
        lines,
        vec!["true", "true", "true", "10 true true", "Some(5)", "0 true", "0", "1"],
    );
}

#[test]
fn test_hash_map_iteration() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    for i in 1..=10
        map.insert i, i * i
    mut key_sum = 0
    mut value_sum = 0
    for (key, value) in &map
        key_sum = key_sum + *key
        value_sum = value_sum + *value
    %println key_sum, " ", value_sum
    mut keys = 0
    for key in map.keys!
        keys = keys + *key
    mut values = 0
    for value in map.values!
        values = values + *value
    %println keys, " ", values
    mut entries = map.iter!
    mut seen = 0
    loop
        match entries.next!
            Option::Some _ => seen = seen + 1
            Option::None => break
    seen.println!
    map.values!.foldl (acc_value -> acc_value.0 + *acc_value.1), 0 .println!
    map.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["55 385", "55 385", "10", "385", "10"]);
}

#[test]
fn test_hash_map_consuming_iteration_moves_entries() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert 1, (String::from "one")
    map.insert 2, (String::from "two")
    mut owned: Vec String = Vec::new!
    mut total = 0
    for (key, text) in map
        total = total + key
        owned.push text
    total.println!
    owned.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["3", "2"]);
}

#[test]
fn test_hash_map_retain_keeps_matching_entries_and_can_mutate() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    for i in 0..20
        map.insert i, i
    map.retain (pair ->
        *pair.1 = *pair.1 * 100
        *pair.0 % 3 == 0)
    map.len! .println!
    six = 6
    seven = 7
    map.get &six .map (val -> *val) .println!
    map.get &seven .map (val -> *val) .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["7", "Some(600)", "None"]);
}

#[test]
fn test_hash_map_clone_is_independent() {
    let output = compile_and_run(
        r#"
main = ->
    mut original = HashMap::new!
    original.insert 1, (String::from "a")
    original.insert 2, (String::from "b")
    mut copy = original.clone!
    copy.insert 3, (String::from "c")
    one = 1
    match copy.get_mut &one
        Option::Some text => text.push_str "!"
        Option::None => ()
    %println original.len!, " ", copy.len!
    match original.get &one
        Option::Some text => text.println!
        Option::None => "missing".println!
    match copy.get &one
        Option::Some text => text.println!
        Option::None => "missing".println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["2 3", "a", "a!"]);
}

#[test]
fn test_hash_map_show() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.println!
    map.insert 7, "seven"
    map.println!
    map.insert 8, "eight"
    shown = map.show!
    (shown == "{7: seven, 8: eight}" || shown == "{8: eight, 7: seven}").println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["{}", "{7: seven}", "true"]);
}

#[test]
fn test_std_hash_map_supports_zero_sized_values() {
    let output = compile_and_run(
        r#"
main = ->
    mut set = HashMap::new!
    set.insert 3, ()
    set.insert 4, ()
    set.insert 3, ()
    three = 3
    five = 5
    set.len! .println!
    set.contains_key &three .println!
    set.contains_key &five .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["2", "true", "false"]);
}

#[test]
fn test_std_hash_map_supports_zero_sized_keys() {
    let output = compile_and_run(
        r#"
struct Empty

impl Eq for Empty

impl PartialEq Empty for Empty
    @== = _ -> true
    @!= = _ -> false

impl Hash for Empty
    @hash = -> 0

main = ->
    mut map = HashMap::new!
    map.insert Empty, 1
    map.insert Empty, 2 .println!
    map.len! .println!
    mut both = HashMap::new!
    both.insert Empty, ()
    both.remove &Empty .println!
    both.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["Some(1)", "1", "Some(())", "0"]);
}

#[test]
fn test_hash_map_private_storage_fields_are_rejected() {
    compile_should_fail(
        r#"
main = ->
    map = HashMap::new!
    x = map.table
    0
"#,
        "Field 'table' of struct 'HashMap' is private",
    );
}

#[test]
fn test_hash_map_str_keys() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert "red", 1
    map.insert "blue", 2
    map.insert "red", 3
    map.len! .println!
    red = "red"
    green = "green"

    match (map.get &red)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    match (map.get &green)
        Option::Some val => *val .println!
        Option::None => -1 .println!

    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["2", "3", "-1"]);
}

#[test]
fn test_hash_map_owned_string_keys() {
    let output = compile_and_run(
        r#"
main = ->
    mut map = HashMap::new!
    for i in 0..100
        map.insert (%format "key-", i), i
    probe = %format "key-", 42
    map.get &probe .map (val -> *val) .println!
    map.remove &probe .println!
    map.len! .println!
    0
"#,
    );

    let lines: Vec<&str> = output.trim().lines().collect();
    assert_eq!(lines, vec!["Some(42)", "Some(42)", "99"]);
}

#[test]
fn test_std_hash_map_drops_keys_and_values() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert (key 1), (value 10)
    map.insert (key 2), (value 20)
    0
"#,
    );

    assert_eq!(sorted_ids(&lines), vec![10, 20, 101, 102]);
}

#[test]
fn test_std_hash_map_overwrite_drops_new_key_and_returns_old_value() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert (key 1), (value 10)
    map.insert (TrackedKey
        id: 1
        drop_id: 102), (value 20)
    "--".println!
    0
"#,
    );

    // The unused new key drops inside `insert`, the returned old value at the
    // end of the statement, and the stored entry with the map.
    assert_eq!(lines[..3], ["102", "10", "--"]);
    assert_eq!(sorted_ids(&lines[3..]), vec![20, 101]);
}

#[test]
fn test_std_hash_map_get_and_contains_borrow_probe_key_without_consuming() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    map.insert (key 1), (value 10)

    get_probe = TrackedKey
        id: 1
        drop_id: 201
    match (map.get &get_probe)
        Option::Some val => (*val).id.println!
        Option::None => -1 .println!
    get_probe.id.println!

    contains_probe = TrackedKey
        id: 1
        drop_id: 202
    map.contains_key &contains_probe .println!
    contains_probe.id.println!

    missing_probe = TrackedKey
        id: 2
        drop_id: 203
    match (map.get &missing_probe)
        Option::Some val => (*val).id.println!
        Option::None => -1 .println!
    missing_probe.id.println!
    "--".println!
    0
"#,
    );

    assert_eq!(lines[..7], ["10", "1", "true", "1", "-1", "2", "--"]);
    assert_eq!(sorted_ids(&lines[7..]), vec![10, 101, 201, 202, 203]);
}

#[test]
fn test_std_hash_map_growth_drops_moved_keys_and_values_once() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    for id in 1..=7
        map.insert (key id), (value (id * 10))
    "--".println!
    0
"#,
    );

    assert_eq!(lines[0], "--", "growth must move entries without dropping them");
    assert_eq!(
        sorted_ids(&lines[1..]),
        vec![10, 20, 30, 40, 50, 60, 70, 101, 102, 103, 104, 105, 106, 107],
    );
}

#[test]
fn test_std_hash_map_remove_retain_and_clear_drop_entries_once() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    for id in 1..=6
        map.insert (key id), (value (id * 10))
    one = key 1
    removed = map.remove &one
    "removed".println!
    map.retain (pair -> (*pair.0).id > 3)
    "retained".println!
    map.clear!
    "cleared".println!
    0
"#,
    );

    let marker = |name: &str| lines.iter().position(|line| line == name).unwrap();
    let (removed, retained, cleared) = (marker("removed"), marker("retained"), marker("cleared"));
    // `remove` drops the stored key and hands the value out.
    assert_eq!(sorted_ids(&lines[..removed]), vec![101]);
    assert_eq!(sorted_ids(&lines[removed + 1..retained]), vec![20, 30, 102, 103]);
    assert_eq!(sorted_ids(&lines[retained + 1..cleared]), vec![40, 50, 60, 104, 105, 106]);
    // Then the probe key and the removed value drop at the end of `main`.
    assert_eq!(sorted_ids(&lines[cleared + 1..]), vec![10, 101]);
}

#[test]
fn test_std_hash_map_consuming_iteration_drops_the_rest_on_break() {
    let lines = run_tracked(
        r#"
main = ->
    mut map = HashMap::new!
    for id in 1..=4
        map.insert (key id), (value (id * 10))
    mut taken = 0
    for (k, v) in map
        taken = taken + 1
        if taken == 2
            break
    "--".println!
    0
"#,
    );

    // Every entry drops exactly once: the two visited ones at the end of
    // their iteration, the other two with the map when the loop breaks.
    let marker = lines.iter().position(|line| line == "--").unwrap();
    assert_eq!(
        sorted_ids(&lines[..marker]),
        vec![10, 20, 30, 40, 101, 102, 103, 104],
    );
    assert!(lines[marker + 1..].is_empty());
}

#[test]
fn test_std_hash_map_clone_drops_both_copies() {
    let output = compile_and_run(
        r#"
struct Noisy
    < id: I64

impl Clone for Noisy
    @clone = -> Noisy
        id: self.id + 1000

impl Drop for Noisy
    ~@drop = ->
        self.id.println!
        return

main = ->
    mut map = HashMap::new!
    map.insert 1, (Noisy
        id: 1)
    copy = map.clone!
    0
"#,
    );

    let mut ids: Vec<i64> = output.trim().lines().map(|l| l.parse().unwrap()).collect();
    ids.sort();
    assert_eq!(ids, vec![1, 1001]);
}
