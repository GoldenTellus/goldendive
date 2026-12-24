//! Credential/payment/identity field-name stems (upstream `SENSITIVE_FIELD`).

#[rustfmt::skip]
const SENSITIVE_STEMS: &[&str] = &[
    "pass", "pwd", "kennw", "wachtw", "hasł", "hasl", "contrase", "senha",
    "mot de passe", "mdp", "parola", "user", "benutzer", "utilisateur", "usuari", "utilizador",
    "utente", "gebruiker", "użytkown", "uzytkown", "nutzer", "login", "log in", "logon",
    "sign in", "signin", "anmeld", "einlogg", "identifiant", "connexion", "inloggen", "accedi",
    "mail", "courriel", "correo", "account", "konto", "compte", "cuenta", "conta",
    "conto", "rekening", "card", "karte", "karten", "carte", "tarjeta", "cartão",
    "cartao", "carta", "kaart", "karta", "karty", "cvv", "cvc", "csc",
    "cvn", "cid", "cryptogramme", "prüfziffer", "pruefziffer", "iban", "swift", "routing",
    "sort code", "bank", "code", "codice", "código", "codigo", "kod", "otp",
    "one-time", "one time", "einmal", "verif", "bestätig", "bestatig", "vérif", "weryfik",
    "controll", "secur", "sécur", "segur", "sicher", "sicur", "beveilig", "bezpiecz",
    "token", "secret", "geheim", "segredo", "secreto", "private", "privat", "privé",
    "privad", "seed", "recover", "recuper", "récupér", "wiederherst", "herstel", "odzysk",
    "ripristin", "phrase", "mnemonic", "wallet", "expir", "ablauf", "gültig", "gultig",
    "verval", "vencim", "caducid", "validade", "scadenz", "ważno", "wazno", "valid thru",
    "valid until", "mm/yy", "mm / yy", "mm/aa", "mm/jj", "holder", "inhaber", "titulaire",
    "titular", "titolare", "kaarthouder", "posiadacz", "digit", "ziffer", "chiffre", "dígito",
    "digito", "cifra", "cijfer", "cyfr", "phone", "telefon", "téléphone", "teléfono",
    "telefone", "telefoon", "mobil", "handy", "cell", "address", "adress", "adresse",
    "direcci", "endereç", "endereco", "indirizz", "adres", "birth", "geburt", "naissance",
    "nacimiento", "nascimento", "urodz", "passport", "passeport", "pasaporte", "reisepass", "paszport",
    "social security", "ssn", "steuer", "fiscal", "tax", "nif", "cpf", "dni",
    "pesel", "number", "nummer", "numéro", "número", "numero", "numer", "credit",
    "crédit", "crédito", "kredit", "debit", "débit", "billing", "payment", "zahlung",
    "paiement", "pago", "pagamento", "pagament", "płatn", "platn", "auth", "2fa",
    "mfa", "two-factor", "two factor", "clave", "sifre", "şifre", "sandi", "losenord",
    "lösenord", "salasana", "heslo", "jelsz", "mat khau", "mật khẩu", "kart", "kartu",
    "thẻ", "blz", "maiden", "answer", "respuesta", "antwort", "reponse", "réponse",
];

#[rustfmt::skip]
const SENSITIVE_OTHER: &[&str] = &[
    "карт", "код", "пароль", "парол", "пин", "пошт", "пользоват", "логин",
    "учетн", "учётн", "почт", "счет", "счёт", "банк", "телефон", "адрес",
    "номер", "подтвержд", "провер", "безопасн", "срок", "действ", "держател", "владел",
    "восстанов", "фраз", "секрет", "ключ", "оплат", "платеж", "платёж", "بطاق",
    "رمز", "كود", "كلمة المرور", "كلمة السر", "مستخدم", "حساب", "بريد", "هاتف",
    "جوال", "عنوان", "رقم", "تحقق", "أمان", "امان", "انتهاء", "صلاحية",
    "حامل", "سري", "استرداد", "استعادة", "عبارة", "مفتاح", "دفع", "कार्ड",
    "कोड", "पासवर्ड", "उपयोगकर्ता", "यूज़र", "यूजर", "पिन", "खाता", "ईमेल",
    "फ़ोन", "फोन", "मोबाइल", "पता", "नंबर", "संख्या", "सत्यापन", "सुरक्षा",
    "समाप्ति", "धारक", "ओटीपी", "पुनर्प्राप्ति", "वाक्यांश", "卡", "码", "碼",
    "密", "用户", "用戶", "帐", "账", "帳", "户", "戶",
    "邮", "郵", "电话", "電話", "手机", "手機", "地址", "号",
    "號", "验证", "驗證", "安全", "有效期", "持卡", "助记", "助記",
    "恢复", "恢復", "私钥", "私鑰", "支付", "验证码", "動態碼", "密码",
    "密碼", "カード", "コード", "パスワード", "ユーザ", "暗証", "口座", "メール",
    "携帯", "住所", "番号", "認証", "確認", "セキュリティ", "有効期限", "名義",
    "秘密", "復元", "リカバリ", "シード", "フレーズ", "카드", "코드", "비밀번호",
    "암호", "사용자", "아이디", "계좌", "이메일", "메일", "전화", "휴대",
    "주소", "번호", "인증", "확인", "보안", "유효", "만료", "소유자",
    "명의", "복구", "시드", "문구", "비밀",
];

#[rustfmt::skip]
const SENSITIVE_WORDS: &[&str] = &[
    "pin", "key", "keys", "id", "ids", "dob", "otp",
];

pub(crate) fn script_of(c: char) -> Option<&'static str> {
    let cp = c as u32;
    match cp {
        0x41..=0x5A
        | 0x61..=0x7A
        | 0x00C0..=0x024F
        | 0x1E00..=0x1EFF
        | 0x2C60..=0x2C7F
        | 0xA720..=0xA7FF => Some("LATIN"),
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => Some("CYRILLIC"),
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => {
            Some("ARABIC")
        }
        0x0900..=0x097F | 0xA8E0..=0xA8FF => Some("DEVANAGARI"),
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F => Some("CJK"),
        0x3040..=0x309F => Some("HIRAGANA"),
        0x30A0..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => Some("KATAKANA"),
        0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xD7B0..=0xD7FF => {
            Some("HANGUL")
        }
        _ => None,
    }
}

fn sensitive_word(tokens: &[&str]) -> bool {
    tokens.iter().any(|t| SENSITIVE_WORDS.contains(t))
}

pub(crate) fn sensitive_match(reading: &str) -> bool {
    if SENSITIVE_STEMS.iter().any(|s| reading.contains(s))
        || SENSITIVE_OTHER.iter().any(|s| reading.contains(s))
    {
        return true;
    }
    let tokens: Vec<&str> = reading
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    sensitive_word(&tokens)
}
