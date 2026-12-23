//! Vecteurs synthétiques de jmethod, comparés octet pour octet.
use crate::{
    Address, Error,
    address::read_qr,
    crypto,
    page::{Start, start},
    session::{Function, Session},
};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("../../tests/data/protocol-vectors.json")).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn block(value: &Value) -> crypto::Block {
    crypto::unhex(text(value)).unwrap().try_into().unwrap()
}

fn page(vector: &Value) -> Start {
    Start {
        space: 3,
        session: 424_242,
        encrypted: vector["encrypt"].as_bool().unwrap(),
        compressed: vector["compress"].as_bool().unwrap(),
        rsa: false,
    }
}

fn demo() -> Address {
    Address::parse("demo").unwrap()
}

#[test]
fn hashes_and_aes_match() {
    let all = vectors();
    let hashes = &all["hashes"];
    assert_eq!(crypto::md5(b""), block(&hashes["md5EmptyHex"]));
    assert_eq!(crypto::md5(b"1234"), block(&hashes["md5Pin1234Hex"]));
    let aes = &all["aesCbcPkcs7"];
    let (key, iv) = (block(&aes["keyHex"]), block(&aes["ivHex"]));
    for case in aes["cases"].as_array().unwrap() {
        let clear = text(&case["plaintextUtf8"]).as_bytes();
        let sealed = crypto::encrypt(clear, &key, &iv);
        assert_eq!(crypto::hex(&sealed), text(&case["ciphertextHex"]));
        assert_eq!(*crypto::decrypt(&sealed, &key, &iv).unwrap(), clear);
    }
    for damaged in [&[][..], &[0; 15], &[0; 16]] {
        assert_eq!(crypto::decrypt(damaged, &key, &iv), Err(Error::Format));
    }
}

#[test]
fn qr_code_opens_with_its_pin_only() {
    let all = vectors();
    let qr = &all["qr"];
    let content = qr["qrData"].to_string();
    let (address, username, token) = read_qr(&content, text(&qr["pin"])).unwrap();
    assert_eq!(address.mobile_page(), text(&qr["expectedMobileURL"]));
    assert_eq!(username.expose(), text(&qr["decodedUsernameUtf8"]));
    assert_eq!(token.expose(), text(&qr["decodedPasswordUtf8"]));
    for pin in ["9999", "123", "12345", "abcd", ""] {
        assert_eq!(read_qr(&content, pin).err(), Some(Error::Qr));
    }
    for content in ["", "[]", "{}", "https://demo.index-education.net"] {
        assert_eq!(read_qr(content, "1234").err(), Some(Error::Qr));
    }
}

#[test]
fn login_key_matches() {
    let all = vectors();
    let login = &all["authentication"];
    let name = text(&login["usernameUtf8"]).to_lowercase();
    assert_eq!(name, text(&login["normalizedUsernameUtf8"]));
    let password = text(&login["normalizedPasswordUtf8"]);
    let key = crypto::login_key(&name, text(&login["aleaUtf8"]), password);
    assert_eq!(*key, block(&login["authKeyHex"]));
    let iv = block(&login["ivHex"]);
    let answer = crypto::encrypt(text(&login["challengeUtf8"]).as_bytes(), &key, &iv);
    assert_eq!(crypto::hex(&answer), text(&login["challengeCipherHex"]));

    let after = &all["afterAuthentication"];
    let sealed = crypto::unhex(text(&after["cleCipherHex"])).unwrap();
    let clear = crypto::decrypt(&sealed, &key, &iv).unwrap();
    let session = crypto::session_key(&clear).unwrap();
    assert_eq!(*session, block(&after["sessionKeyHex"]));
    for damaged in [&b""[..], b"1,,2", b"256", b"-1", b"\xff"] {
        assert_eq!(crypto::session_key(damaged), Err(Error::Format));
    }
}

#[test]
fn envelopes_match_with_and_without_compression_and_encryption() {
    let all = vectors();
    for vector in all["requests"].as_array().unwrap() {
        let (key, iv) = (block(&vector["keyHex"]), block(&vector["ivHex"]));
        let session = Session::for_vectors(demo(), page(vector), key, iv, 7);
        let json = text(&vector["serializedDataUtf8"]);
        let payload: Value = serde_json::from_str(json).unwrap();
        let (url, envelope) = session.envelope_for_vectors("PageEmploiDuTemps", &payload);
        assert_eq!(url, text(&vector["expectedURL"]));
        assert_eq!(envelope["no"], vector["expectedOrderHex"]);
        assert_eq!(envelope["session"], vector["expectedEnvelope"]["session"]);
        if vector["compress"] == false && vector["encrypt"] == false {
            assert_eq!(envelope["dataSec"], vector["expectedDataSec"]);
            continue;
        }
        // Deux compresseurs peuvent donner des octets différents pour le même texte :
        // comparer ce que le serveur relit, et les octets exacts sans compression.
        let open = |sealed: &Value| {
            let mut bytes = crypto::unhex(text(sealed)).unwrap();
            if vector["encrypt"] == true {
                bytes = crypto::decrypt(&bytes, &key, &iv).unwrap().to_vec();
            }
            if vector["compress"] == true {
                bytes = crypto::inflate(&bytes, 10_000).unwrap();
                bytes = crypto::unhex(std::str::from_utf8(&bytes).unwrap()).unwrap();
            }
            serde_json::from_slice::<Value>(&bytes).unwrap()
        };
        assert_eq!(open(&vector["expectedDataSec"]), payload);
        assert_eq!(open(&envelope["dataSec"]), payload);
        if vector["compress"] == false {
            let exact = session.seal(json.as_bytes()).unwrap();
            assert_eq!(exact, text(&vector["expectedDataSec"]));
        }
    }
}

#[test]
fn responses_open() {
    let all = vectors();
    for vector in all["responses"].as_array().unwrap() {
        let (key, iv) = (block(&vector["keyHex"]), block(&vector["ivHex"]));
        let session = Session::for_vectors(demo(), page(vector), key, iv, 7);
        let opened = session.unseal(&vector["wireDataSec"]).unwrap();
        assert_eq!(opened, vector["expectedDecodedDataSec"]);
    }
}

#[test]
fn a_response_that_inflates_too_much_is_refused() {
    let bomb = crypto::deflate(&vec![b' '; 100_000]).unwrap();
    assert!(bomb.len() < 1000);
    assert_eq!(crypto::inflate(&bomb, 99_999), Err(Error::Format));
    assert_eq!(crypto::inflate(&bomb, 100_000).unwrap().len(), 100_000);
    let cut = &bomb[..bomb.len() / 2];
    assert_eq!(crypto::inflate(cut, 100_000), Err(Error::Format));
}

#[test]
fn rsa_block_has_the_size_of_the_key() {
    let (one, two) = (
        crypto::rsa(&[7; 16]).unwrap(),
        crypto::rsa(&[7; 16]).unwrap(),
    );
    assert_eq!((one.len(), two.len()), (128, 128));
    assert_ne!(one, two, "remplissage aléatoire");
}

#[test]
fn start_attributes_are_typed() {
    let all = vectors();
    let expected = Start {
        space: 3,
        session: 424_242,
        encrypted: true,
        compressed: false,
        rsa: false,
    };
    assert_eq!(start(text(&all["htmlParsing"]["sample"])), Ok(expected));
    let web = start(r#"<body onload="x"><script>Restart({}); Start ({"h":7,"d":true,"a":3})"#);
    assert_eq!(
        web.map(|s| (s.space, s.session, s.encrypted)),
        Ok((3, 7, false))
    );
    let quoted = start(r"Start({'h':'7',a:3,e:'é\'},',CrA:'false',http:true})").unwrap();
    assert!(!quoted.encrypted && quoted.rsa);
    for page in [
        "",
        "Start",
        "Start(",
        "Start({",
        "Start({h:1",
        "Start({h:1})",
        "Start({h:-1,a:3})",
        "Start({h:x,a:3})",
        "Start({h:99999999999999999999,a:3})",
        "Start({h:'1,a:3})",
        "Restart({h:1,a:3})",
    ] {
        assert_eq!(start(page), Err(Error::Format), "{page}");
    }
}

/// Sans borne, cette page demanderait des heures.
#[test]
fn a_hostile_page_is_read_in_bounded_time() {
    let page = "Start({".repeat(1_000_000);
    assert_eq!(start(&page), Err(Error::Format));
    let accents = format!("Start({{{}", "é".repeat(5000));
    assert_eq!(start(&accents), Err(Error::Format));
}

#[test]
fn only_reading_functions_exist() {
    let all = vectors();
    let mut allowed: Vec<&str> = all["safety"]["readOnlyFunctionIds"]
        .as_array()
        .unwrap()
        .iter()
        .map(text)
        .collect();
    allowed.push("DernieresNotes");
    for function in Function::ALL {
        let name = function.wire_name();
        assert!(
            allowed.contains(&name) && !name.starts_with("Saisie"),
            "{name}"
        );
    }
}

#[test]
fn addresses_stay_on_the_hosted_student_space() {
    let page = "https://demo.index-education.net/pronote/eleve.html?login=true";
    for input in [
        "demo",
        " DEMO ",
        "demo.index-education.net",
        "https://demo.index-education.net/",
        "https://demo.index-education.net/pronote",
        "https://demo.index-education.net/pronote/",
        "HTTPS://Demo.Index-Education.net/pronote/eleve.html",
        "https://demo.index-education.net/pronote/mobile.eleve.html?fd=1#x",
    ] {
        let address = Address::parse(input);
        assert_eq!(
            address.map(|a| a.web_page()).as_deref(),
            Ok(page),
            "{input}"
        );
    }
    let other = Address::parse("demo.index-education.net/autre/eleve.html").unwrap();
    assert!(other.web_page().contains(".net/autre/eleve.html?"));
    for input in [
        "",
        "é",
        "http://demo.index-education.net/pronote/eleve.html",
        "file://demo.index-education.net/pronote/eleve.html",
        "https://index-education.net/pronote/eleve.html",
        "https://.index-education.net/pronote/eleve.html",
        "https://demo.index-education.net.exemple.org/pronote/eleve.html",
        "https://exemple.org/demo.index-education.net/eleve.html",
        "https://exemple.org#.index-education.net/pronote/eleve.html",
        "https://exemple.org\\.index-education.net/pronote/eleve.html",
        "https://x@demo.index-education.net/pronote/eleve.html",
        "https://demo.index-education.net:8443/pronote/eleve.html",
        "https://demo.index-education.net/../eleve.html",
        "https://demo.index-education.net/a//eleve.html",
        "https://demo.index-education.net/%2e/eleve.html",
        &"a".repeat(301),
    ] {
        assert_eq!(Address::parse(input), Err(Error::Address), "{input}");
    }
    for page in ["parent.html", "mobile.parent.html", "professeur.html"] {
        let input = format!("https://demo.index-education.net/pronote/{page}");
        assert_eq!(Address::parse(&input), Err(Error::NotStudent));
    }
}
