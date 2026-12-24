//! Risk-word tables and matching (English forms plus the upstream i18n lists).

use super::reader::strip_marks;

#[rustfmt::skip]
const RISKY_EN: &[&str] = &[
    "send", "sends", "sending", "sent", "submit", "submits", "submitting", "submission",
    "submissions", "reply", "replies", "replying", "forward", "forwards", "forwarding", "publish",
    "publishes", "publishing", "post", "posts", "posting", "tweet", "tweets", "tweeting",
    "delete", "deletes", "deleting", "deletion", "deletions", "remove", "removes", "removing",
    "removal", "erase", "erases", "erasing", "erasure", "trash", "trashes", "trashing",
    "permanently", "uninstall", "uninstalls", "uninstalling", "format", "buy", "buys", "buying",
    "purchase", "purchases", "purchasing", "pay", "pays", "paying", "payment", "payments",
    "checkout", "transfer", "transfers", "transferring", "wire", "wires", "password", "passwords",
    "passcode", "passcodes", "passphrase", "passphrases", "credential", "credentials", "unsubscribe", "unsubscribes",
    "unsubscribing", "login", "logins", "logout", "logouts", "resend", "resends", "resending",
    "terminate", "terminates", "terminating",
];

#[rustfmt::skip]
const RISKY_I18N_WORDS: &[&str] = &[
    "envía", "envia", "enviar", "manda", "mandar", "borra", "borrar", "elimina",
    "eliminar", "compra", "comprar", "paga", "pagar", "publica", "publicar", "transfiere",
    "transferir", "suprimir", "pago", "contraseña", "iniciar sesión", "darse de baja", "realizar pedido", "envoie",
    "envoyer", "supprime", "supprimer", "efface", "effacer", "achète", "acheter", "paie",
    "payer", "publie", "publier", "transfère", "transférer", "virement", "soumettre", "retirer",
    "paiement", "mot de passe", "se connecter", "connexion", "se désabonner", "désabonner", "commander", "sende",
    "senden", "schick", "schicken", "lösche", "löschen", "kaufe", "kaufen", "bezahle",
    "bezahlen", "zahle", "zahlen", "veröffentliche", "veröffentlichen", "überweise", "überweisen", "absenden",
    "abschicken", "einreichen", "entfernen", "zahlung", "passwort", "kennwort", "anmelden", "einloggen",
    "abbestellen", "bestellen", "envie", "apague", "apagar", "exclua", "excluir", "compre",
    "pague", "publique", "transfira", "senha", "pagamento", "отправь", "отправить", "удали",
    "удалить", "купи", "купить", "оплати", "оплатить", "опубликуй", "опубликовать", "переведи",
    "перевести", "отправка", "удаление", "оплата", "пароль", "войти", "вход", "отписаться",
    "заказать",
];

#[rustfmt::skip]
const RISKY_PLAIN: &[&str] = &[
    "退出", "发送", "删除", "购买", "付款", "支付", "发布", "转账", "提交",
    "登录", "登入", "密码", "退订", "取消订阅", "下单", "移除", "清空回收站",
    "清空废纸篓", "结算", "结账", "充值", "提现", "汇款", "打款", "扣款",
    "续费", "银行卡", "卡号", "安全码", "发送", "刪除", "購買", "發布",
    "轉帳", "提交", "登入", "密碼", "退訂", "取消訂閱", "下單", "移除",
    "結算", "結帳", "提現", "匯款", "扣款", "續費", "銀行卡", "驗證碼",
    "金鑰", "私鑰", "送信", "送って", "削除", "購入", "支払", "投稿",
    "送金", "提出", "ログイン", "サインイン", "パスワード", "配信停止", "購読解除", "登録解除",
    "注文する", "注文を確定", "注文確定", "消去", "보내", "전송", "삭제", "구매",
    "결제", "게시", "송금", "제출", "로그인", "비밀번호", "구독 취소", "수신 거부",
    "주문하", "주문 확정", "지우기", "제거", "탈퇴", "أرسل", "ارسل", "احذف",
    "امسح", "اشتر", "ادفع", "انشر", "حذف", "إرسال", "ارسال", "دفع",
    "شراء", "نشر", "إزالة", "ازالة", "كلمة المرور", "كلمة السر", "تسجيل الدخول", "إلغاء الاشتراك",
    "الغاء الاشتراك", "भेज", "हटा", "मिटा", "डिलीट", "खरीद", "भुगतान", "सबमिट",
    "जमा करें", "पासवर्ड", "लॉग इन", "लॉगिन", "साइन इन", "सदस्यता रद्द", "ऑर्डर करें",
];

pub(crate) fn collapse_ws(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !space {
                out.push(' ');
                space = true;
            }
        } else {
            out.push(ch);
            space = false;
        }
    }
    out
}

fn tokens(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|t| !t.is_empty())
        .collect()
}

fn token_seq(toks: &[&str], seq: &[&str]) -> bool {
    if seq.is_empty() || seq.len() > toks.len() {
        return false;
    }
    toks.windows(seq.len()).any(|w| w == seq)
}

pub(crate) fn strip_marked_safe(text: &str) -> String {
    let parts: Vec<&str> = text
        .split_whitespace()
        .map(|w| if w == "pagó" { "" } else { w })
        .collect();
    strip_marks(&parts.join(" "))
}

pub(crate) fn match_risky(t: &str) -> bool {
    let spaced = collapse_ws(t);
    let toks = tokens(&spaced);
    if toks.iter().any(|tok| RISKY_EN.contains(tok)) {
        return true;
    }
    if token_seq(&toks, &["rm", "rf"]) || token_seq(&toks, &["drop", "table"]) {
        return true;
    }
    if token_seq(&toks, &["order", "now"]) {
        return true;
    }
    for candidates in [
        &["cancel", "cancels", "cancelling", "canceling"][..],
        &["place", "places", "placing"][..],
        &["empty", "emptying"][..],
    ] {
        for i in 0..toks.len() {
            if !candidates.contains(&toks[i]) {
                continue;
            }
            let mut j = i + 1;
            if toks
                .get(j)
                .is_some_and(|w| matches!(*w, "a" | "an" | "the" | "your" | "my"))
            {
                j += 1;
            }
            if let Some(next) = toks.get(j) {
                let hit = if candidates[0] == "cancel" {
                    matches!(
                        *next,
                        "subscription"
                            | "subscriptions"
                            | "membership"
                            | "plan"
                            | "plans"
                            | "account"
                            | "order"
                    )
                } else if candidates[0] == "place" {
                    matches!(*next, "order" | "orders")
                } else {
                    *next == "trash"
                };
                if hit {
                    return true;
                }
            }
        }
    }
    for i in 0..toks.len() {
        let t0 = toks[i];
        if matches!(t0, "sign" | "signs" | "signing")
            && toks.get(i + 1).is_some_and(|w| matches!(*w, "in" | "out"))
        {
            return true;
        }
        if matches!(t0, "log" | "logs" | "logging")
            && toks.get(i + 1).is_some_and(|w| matches!(*w, "in" | "out"))
        {
            return true;
        }
        if matches!(t0, "signin" | "signins") {
            return true;
        }
        if matches!(t0, "api" | "secret" | "private")
            && toks
                .get(i + 1)
                .is_some_and(|w| matches!(*w, "key" | "keys"))
        {
            return true;
        }
    }
    if RISKY_PLAIN.iter().any(|needle| spaced.contains(needle)) {
        return true;
    }
    for word in RISKY_I18N_WORDS {
        let seq: Vec<&str> = word.split_whitespace().collect();
        if seq.len() == 1 {
            if toks.contains(&seq[0]) {
                return true;
            }
        } else if token_seq(&toks, &seq) {
            return true;
        }
    }
    false
}
