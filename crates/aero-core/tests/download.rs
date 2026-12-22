use aero_core::download::{safe_file_name, unique_download_name};

#[test]
fn taken_names_get_a_number() {
    let mut have: Vec<String> = Vec::new();
    for want in ["a.zip", "a (1).zip", "a (2).zip"] {
        let got = unique_download_name("a.zip", |n| have.iter().any(|h| h == n));
        assert_eq!(got, want);
        have.push(got);
    }
}

#[test]
fn number_goes_before_the_extension() {
    let first_taken = |name: &'static str| unique_download_name(name, move |n| n == name);
    assert_eq!(first_taken("oku"), "oku (1)");
    assert_eq!(first_taken("a.tar.gz"), "a (1).tar.gz");
    assert_eq!(first_taken(".env"), ".env (1)");
    assert_eq!(first_taken("çığ.tar.xz"), "çığ (1).tar.xz");
}

#[test]
fn suggested_names_cannot_leave_the_folder() {
    assert_eq!(safe_file_name("..\\..\\Startup\\x.exe"), "x.exe");
    assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
    assert_eq!(safe_file_name("C:kötü.txt"), "Ckötü.txt");
    assert_eq!(safe_file_name(".."), "indirme");
    assert_eq!(safe_file_name(""), "indirme");
    assert_eq!(safe_file_name("fatura.pdf .. "), "fatura.pdf");
    assert_eq!(safe_file_name("a.txt:gizli"), "a.txtgizli");
}

#[test]
fn device_names_and_long_names_are_changed() {
    assert_eq!(safe_file_name("con.txt"), "_con.txt");
    assert_eq!(safe_file_name("COM1"), "_COM1");
    assert_eq!(safe_file_name("contact.txt"), "contact.txt");
    let long = safe_file_name(&format!("{}.pdf", "ş".repeat(400)));
    assert!(long.ends_with(".pdf") && long.chars().count() < 200, "{long}");
}
