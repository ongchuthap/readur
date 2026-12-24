//! Made-up Vietnamese and English papers, with the mistakes a scanner makes. Everything in them
//! is invented; they stand in for a real archive in tests and measurements.

// Each suite uses some of it.
#![allow(dead_code)]

/// Numbers that look random and are the same every time.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def0)
    }

    pub fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.roll() % n as u64) as usize
    }

    pub fn between(&mut self, a: usize, b: usize) -> usize {
        a + self.below(b - a + 1)
    }

    pub fn chance(&mut self, p: f64) -> bool {
        (self.roll() >> 11) as f64 / ((1u64 << 53) as f64) < p
    }

    pub fn pick<'a, T: ?Sized>(&mut self, from: &[&'a T]) -> &'a T {
        from[self.below(from.len())]
    }

    pub fn person(&mut self) -> String {
        let family = [
            "Nguyễn", "Trần", "Lê", "Phạm", "Hoàng", "Phan", "Vũ", "Đặng", "Bùi", "Đỗ",
        ];
        let middle = [
            "Văn", "Thị", "Đức", "Minh", "Thu", "Quốc", "Ngọc", "Hữu", "Thanh", "Kim",
        ];
        let given = [
            "An", "Bình", "Cường", "Dung", "Hà", "Hải", "Hương", "Khánh", "Lan", "Long", "Mai",
            "Nam", "Nga", "Phong", "Phúc", "Quân", "Sơn", "Thảo", "Trang", "Tuấn",
        ];
        format!(
            "{} {} {}",
            self.pick(&family),
            self.pick(&middle),
            self.pick(&given)
        )
    }

    pub fn english_person(&mut self) -> String {
        let given = [
            "Alice", "Brian", "Carol", "David", "Emma", "Frank", "Grace", "Henry",
        ];
        let family = [
            "Miller", "Carter", "Hughes", "Porter", "Bennett", "Fisher", "Walsh",
        ];
        format!("{} {}", self.pick(&given), self.pick(&family))
    }

    /// "1.250.000"
    pub fn amount(&mut self) -> String {
        let (millions, thousands) = (self.between(1, 29), self.below(1000));
        format!("{millions}.{thousands:03}.{:03}", self.below(1000))
    }

    pub fn digits(&mut self, n: usize) -> String {
        (0..n)
            .map(|i| char::from(b'0' + self.between(usize::from(i == 0), 9) as u8))
            .collect()
    }

    pub fn date(&mut self) -> (usize, usize, usize) {
        (
            self.between(1, 28),
            self.between(1, 12),
            self.between(2018, 2026),
        )
    }

    pub fn address(&mut self) -> String {
        let street = [
            "Lê Lợi",
            "Trần Phú",
            "Nguyễn Trãi",
            "Hai Bà Trưng",
            "Lý Thường Kiệt",
        ];
        let town = ["Hà Nội", "Đà Nẵng", "Huế", "Cần Thơ", "Hải Phòng"];
        format!(
            "Số {} đường {}, {}",
            self.between(1, 300),
            self.pick(&street),
            self.pick(&town)
        )
    }

    /// Some of `lines` in their order, so that no two papers read the same.
    fn some(&mut self, lines: &[&str]) -> String {
        let kept: Vec<&str> = lines.iter().copied().filter(|_| self.chance(0.7)).collect();
        kept.join("\n")
    }
}

/// A made-up paper and what it truly is.
#[derive(Debug, Clone)]
pub struct Made {
    pub name: String,
    pub kind: &'static str,
    pub issuer: String,
    pub text: String,
    pub labels: Vec<&'static str>,
}

const STATE_HEAD: &str = "CỘNG HOÀ XÃ HỘI CHỦ NGHĨA VIỆT NAM\nĐộc lập - Tự do - Hạnh phúc";

pub const KINDS: usize = 20;

/// The `kind`-th kind of paper there is.
pub fn paper(dice: &mut Dice, kind: usize) -> Made {
    let (d, m, y) = dice.date();
    let day = format!("ngày {d:02} tháng {m:02} năm {y}");
    let who = dice.person();
    match kind {
        0 => decision(dice, &day, &who, "Khen thưởng"),
        1 => decision(dice, &day, &who, "Nhân sự"),
        2 => {
            let issuer = dice.pick(&[
                "Sở Giáo dục và Đào tạo",
                "Uỷ ban nhân dân quận Ba Đình",
                "Sở Y tế",
            ]);
            let text = format!(
                "{}\n{STATE_HEAD}\nSố: {}/CV-VP\nV/v phối hợp triển khai nhiệm vụ năm {y}\n{day}\nKính gửi: Các đơn vị trực thuộc\n{}\nĐề nghị các đơn vị nghiêm túc triển khai thực hiện, báo cáo kết quả trước ngày {}/{m}/{y}.\nNơi nhận: Như trên; Lưu VT\nCHÁNH VĂN PHÒNG\n{who}",
                issuer.to_uppercase(), dice.between(1, 3000),
                dice.some(&[
                    "Thực hiện chỉ đạo của cấp trên về việc tăng cường công tác quản lý trên địa bàn",
                    "Để kịp thời tổng hợp báo cáo, văn phòng đề nghị các đơn vị cung cấp số liệu",
                    "Trong quá trình thực hiện nếu có vướng mắc, đề nghị phản ánh về văn phòng",
                    "Căn cứ kế hoạch công tác năm và tình hình thực tế của đơn vị",
                ]), d
            );
            made(
                format!("cv_{}.pdf", dice.digits(4)),
                "Công văn",
                issuer,
                text,
                vec!["Công văn"],
            )
        }
        3 => {
            let company = dice.pick(&["Công ty Điện lực Ba Đình", "Công ty Điện lực Thanh Xuân"]);
            let text = electricity(dice, company, m, y, &who);
            let name = dice.pick(&["tien dien", "hoa don", "scan"]).to_string();
            made(
                format!("{name} {m}-{y}.pdf"),
                "Hoá đơn",
                company,
                text,
                vec!["Tiền điện", "Hoá đơn"],
            )
        }
        4 => {
            let company = "Công ty Nước sạch số 3";
            let text = format!(
                "{}\nTHÔNG BÁO TIỀN NƯỚC\nKỳ tháng {m:02}/{y}\nKhách hàng: {who}\nĐịa chỉ: {}\nMã khách hàng: {}\nChỉ số cũ {} chỉ số mới {}\nKhối lượng nước sạch tiêu thụ {} m3\nThuế GTGT 5%, phí bảo vệ môi trường 10%\nTổng cộng tiền thanh toán: {} đồng\n{}",
                company.to_uppercase(), dice.address(), dice.digits(9), dice.digits(4), dice.digits(4),
                dice.between(5, 60), dice.amount(),
                dice.some(&["Quý khách vui lòng thanh toán trước ngày hết hạn", "Mọi thắc mắc xin liên hệ tổng đài chăm sóc khách hàng", "Hoá đơn điện tử có giá trị như hoá đơn giấy"])
            );
            made(
                format!("nuoc_{m}_{y}.pdf"),
                "Hoá đơn",
                company,
                text,
                vec!["Tiền nước", "Hoá đơn"],
            )
        }
        5 => {
            let bank = dice.pick(&["Ngân hàng Sao Mai", "Ngân hàng Bến Thành"]);
            let lines: String = (0..dice.between(6, 14))
                .map(|_| {
                    let what = dice.pick(&[
                        "Chuyển tiền",
                        "Rút tiền ATM",
                        "Thanh toán thẻ",
                        "Nhận lương",
                        "Nạp điện thoại",
                        "Thanh toán tiền điện",
                    ]);
                    format!(
                        "{:02}/{m:02}/{y} {what} {} {}\n",
                        dice.between(1, 28),
                        dice.amount(),
                        dice.amount()
                    )
                })
                .collect();
            let text = format!(
                "{}\nSAO KÊ TÀI KHOẢN\nTừ ngày 01/{m:02}/{y}\nChủ tài khoản: {who}\nSố tài khoản: {}\nNgày giao dịch Nội dung Số tiền Số dư\n{lines}Số dư cuối kỳ: {} VND",
                bank.to_uppercase(), dice.digits(12), dice.amount()
            );
            made(
                format!("sao ke {m}.{y}.pdf"),
                "Sao kê",
                bank,
                text,
                vec!["Ngân hàng"],
            )
        }
        6 => {
            let text = format!(
                "{STATE_HEAD}\nHỢP ĐỒNG THUÊ NHÀ\nHôm nay, {day}, chúng tôi gồm có:\nBên cho thuê (Bên A): {who}\nCCCD số {}\nBên thuê (Bên B): {}\nĐiều 1. Bên A đồng ý cho Bên B thuê căn nhà tại {}\nĐiều 2. Giá thuê {} đồng mỗi tháng\n{}\nĐại diện bên A Đại diện bên B",
                dice.digits(12), dice.person(), dice.address(), dice.amount(),
                dice.some(&["Điều 3. Bên B đặt cọc hai tháng tiền nhà", "Điều 4. Hai bên cam kết thực hiện đúng các điều khoản của hợp đồng", "Điều 5. Hợp đồng được lập thành hai bản có giá trị như nhau", "Tiền điện, tiền nước do Bên B tự thanh toán"])
            );
            made(
                format!("hd thue nha {}.docx", dice.digits(2)),
                "Hợp đồng",
                &who,
                text,
                vec!["Hợp đồng", "Nhà đất"],
            )
        }
        7 => {
            let company = dice.pick(&["Công ty TNHH Hoa Sen Trắng", "Công ty Cổ phần Gió Đông"]);
            let text = format!(
                "{STATE_HEAD}\nHỢP ĐỒNG LAO ĐỘNG\nSố: {}/HĐLĐ\n{day}\nNgười sử dụng lao động: {company}\nNgười lao động: {who}, sinh năm {}\nCCCD số {}\nMức lương chính: {} đồng/tháng\n{}\nNgười lao động Người sử dụng lao động",
                dice.between(1, 400), dice.between(1970, 2003), dice.digits(12), dice.amount(),
                dice.some(&["Thời hạn hợp đồng mười hai tháng", "Thời giờ làm việc tám giờ mỗi ngày", "Người lao động được đóng bảo hiểm xã hội, bảo hiểm y tế theo quy định", "Hai bên cam kết thực hiện đúng các điều khoản của hợp đồng"])
            );
            made(
                format!("HDLD {who}.pdf"),
                "Hợp đồng",
                company,
                text,
                vec!["Hợp đồng", "Công việc"],
            )
        }
        8 => {
            let company = dice.pick(&["Bảo hiểm Bình Yên", "Bảo hiểm Hướng Dương"]);
            let text = format!(
                "{}\nGIẤY CHỨNG NHẬN BẢO HIỂM\nSố hợp đồng: {}\nNgười được bảo hiểm: {who}\nThời hạn bảo hiểm từ {d:02}/{m:02}/{y} đến {d:02}/{m:02}/{}\nPhí bảo hiểm: {} đồng\n{}",
                company.to_uppercase(), dice.digits(10), y + 1, dice.amount(),
                dice.some(&["Quyền lợi bảo hiểm nằm viện, phẫu thuật, tai nạn", "Khi xảy ra sự kiện bảo hiểm, quý khách liên hệ đường dây nóng", "Người thụ hưởng theo quy định của pháp luật", "Điều khoản loại trừ xem mặt sau"])
            );
            made(
                format!("bao hiem {y}.pdf"),
                "Giấy chứng nhận",
                company,
                text,
                vec!["Bảo hiểm"],
            )
        }
        9 => school(dice, &day, &who, y),
        10 => {
            let company = dice.pick(&["Bệnh viện Đa khoa Hồng Hà", "Phòng khám Tâm An"]);
            let text = format!(
                "{}\nĐƠN THUỐC\nHọ tên: {who} Tuổi: {}\nChẩn đoán: {}\n{}\n{day}\nBác sĩ điều trị\n{}",
                company.to_uppercase(), dice.between(3, 85), dice.pick(&["Viêm họng cấp", "Tăng huyết áp", "Đau dạ dày", "Viêm mũi dị ứng"]),
                dice.some(&["Paracetamol 500mg ngày uống 2 lần", "Amoxicillin 500mg ngày uống 3 lần sau ăn", "Vitamin C ngày 1 viên", "Omeprazol 20mg uống trước ăn sáng", "Tái khám sau 7 ngày"]), dice.person()
            );
            made(
                format!("don thuoc {d}.{m}.jpg"),
                "Đơn thuốc",
                company,
                text,
                vec!["Sức khoẻ"],
            )
        }
        11 => {
            let text = format!(
                "TỔNG CỤC THUẾ\nTHÔNG BÁO NỘP THUẾ\nSố: {}/TB-CCT\nNgười nộp thuế: {who}\nMã số thuế: {}\nLoại thuế: {}\nSố tiền phải nộp: {} đồng\nHạn nộp: {d:02}/{m:02}/{y}\n{}",
                dice.between(1, 9000), dice.digits(10), dice.pick(&["Thu nhập cá nhân", "Sử dụng đất phi nông nghiệp"]), dice.amount(),
                dice.some(&["Quá thời hạn trên người nộp thuế phải nộp tiền chậm nộp theo quy định", "Người nộp thuế nộp tiền vào kho bạc nhà nước hoặc ngân hàng uỷ nhiệm thu", "Mọi vướng mắc đề nghị liên hệ chi cục thuế"])
            );
            made(
                format!("thue {y}.pdf"),
                "Thông báo",
                "Chi cục Thuế",
                text,
                vec!["Thuế"],
            )
        }
        12 => {
            let text = format!(
                "{STATE_HEAD}\nGIẤY CHỨNG NHẬN KIỂM ĐỊNH\nBiển đăng ký: {}A-{}\nSố khung: {}\nSố máy: {}\nNhãn hiệu: {}\nCó hiệu lực đến hết ngày {d:02}/{m:02}/{y}\n{}",
                dice.between(11, 99), dice.digits(5), dice.digits(11), dice.digits(8), dice.pick(&["TOYOTA", "HONDA", "MAZDA"]),
                dice.some(&["Trung tâm đăng kiểm xe cơ giới", "Khối lượng bản thân 1200 kg", "Số người cho phép chở 5"])
            );
            made(
                format!("dang kiem {}.jpg", dice.digits(3)),
                "Giấy chứng nhận",
                "Trung tâm Đăng kiểm",
                text,
                vec!["Xe cộ"],
            )
        }
        13 => english(
            dice,
            "Invoice",
            "INVOICE",
            "Northwind Hosting Ltd",
            "Invoices",
            &[
                "Payment due within 30 days",
                "Virtual server monthly fee",
                "Domain renewal",
                "Please quote the invoice number",
                "VAT 20%",
            ],
        ),
        14 => english(
            dice,
            "Bank statement",
            "ACCOUNT STATEMENT",
            "Riverside Bank",
            "Bank",
            &[
                "Opening balance",
                "Card payment groceries",
                "Direct debit council tax",
                "Standing order rent",
                "Closing balance",
                "Interest rate 1.2%",
            ],
        ),
        15 => english(
            dice,
            "Policy",
            "HOME INSURANCE POLICY",
            "Harbour Mutual",
            "Insurance",
            &[
                "The insurer will indemnify the policyholder against loss",
                "Buildings and contents cover",
                "Excess applies to each claim",
                "Exclusions are listed overleaf",
                "Annual premium",
            ],
        ),
        16 => english(
            dice,
            "Contract",
            "SERVICE AGREEMENT",
            "Oakfield Studio",
            "Contracts",
            &[
                "This agreement is made between the client and the contractor",
                "Either party may terminate with one month's notice",
                "Confidential information shall not be disclosed",
                "Governing law England and Wales",
                "Fees are payable monthly",
            ],
        ),
        17 => english(
            dice,
            "Report",
            "SCHOOL REPORT",
            "Elmwood Primary School",
            "School",
            &[
                "Reading and writing: good progress",
                "Mathematics: working at the expected level",
                "Attendance 96%",
                "Class teacher comments",
                "Works well with other pupils",
            ],
        ),
        18 => english(
            dice,
            "Letter",
            "APPOINTMENT LETTER",
            "St Mary Hospital",
            "Health",
            &[
                "Your appointment with the consultant",
                "Please bring a list of your medication",
                "Outpatient clinic, level 2",
                "If you cannot attend, please telephone us",
            ],
        ),
        _ => {
            let text = format!(
                "{}\n{}",
                dice.pick(&[
                    "Danh sách đi chợ cuối tuần",
                    "Ghi chép họp nhóm",
                    "Công thức nấu ăn",
                    "Lịch trình du lịch",
                    "Meeting notes",
                    "Shopping list"
                ]),
                dice.some(&[
                    "thịt bò, cà rốt, khoai tây, hành lá",
                    "Gọi điện cho thợ sửa ống nước",
                    "Ngày 1 tham quan phố cổ, ngày 2 đi biển",
                    "Discuss the roadmap and next steps",
                    "milk, eggs, bread and butter",
                    "đặt vé tàu khứ hồi, khách sạn hai đêm",
                    "ướp thịt với nước mắm và tiêu trong ba mươi phút"
                ])
            );
            made(
                format!("note {}.txt", dice.digits(3)),
                "",
                "",
                text,
                Vec::new(),
            )
        }
    }
}

fn made(
    name: String,
    kind: &'static str,
    issuer: &str,
    text: String,
    labels: Vec<&'static str>,
) -> Made {
    Made {
        name,
        kind,
        issuer: issuer.to_string(),
        text,
        labels,
    }
}

/// A decision about one person. `about` is both its subject and its label.
pub fn decision(dice: &mut Dice, day: &str, who: &str, about: &'static str) -> Made {
    let issuer = dice.pick(&[
        "Uỷ ban nhân dân tỉnh Sông Lam",
        "Bộ Giao thông Liên vận",
        "Trường Đại học Đông Đô",
    ]);
    let title = if about == "Khen thưởng" {
        "Về việc khen thưởng thành tích xuất sắc"
    } else {
        "Về việc bổ nhiệm cán bộ"
    };
    let article = if about == "Khen thưởng" {
        format!("Tặng Bằng khen cho ông (bà) {who} đã có thành tích xuất sắc trong công tác, kèm theo tiền thưởng {} đồng", dice.amount())
    } else {
        format!(
            "Bổ nhiệm ông (bà) {who}, sinh ngày {:02}/{:02}/{}, giữ chức vụ {}, hệ số phụ cấp 0,{}",
            dice.between(1, 28),
            dice.between(1, 12),
            dice.between(1965, 1995),
            dice.pick(&["Trưởng phòng", "Phó Trưởng phòng", "Phó Giám đốc"]),
            dice.between(2, 9)
        )
    };
    let number = format!(
        "{}/QĐ-{}",
        dice.between(1, 4999),
        dice.pick(&["UBND", "BGT", "ĐHĐĐ"])
    );
    let text = decision_text(
        issuer,
        &number,
        day,
        title,
        &article,
        &dice.person(),
        &dice.some(&[
            "Căn cứ Nghị định quy định chức năng, nhiệm vụ, quyền hạn",
            "Xét thành tích và năng lực công tác",
            "Căn cứ biên bản họp hội đồng",
        ]),
    );
    made(
        format!("QD {}.pdf", number.replace('/', "-")),
        "Quyết định",
        issuer,
        text,
        vec!["Quyết định", about],
    )
}

pub fn decision_text(
    issuer: &str,
    number: &str,
    day: &str,
    title: &str,
    article: &str,
    signer: &str,
    reasons: &str,
) -> String {
    format!(
        "{}\n{STATE_HEAD}\nSố: {number}\n{day}\nQUYẾT ĐỊNH\n{title}\nCHỦ TỊCH\nCăn cứ Luật Tổ chức chính quyền địa phương;\nTheo đề nghị của Chánh Văn phòng và Giám đốc Sở Nội vụ,\n{reasons}\nQUYẾT ĐỊNH:\nĐiều 1. {article}.\nĐiều 2. Quyết định này có hiệu lực kể từ ngày ký.\nĐiều 3. Chánh Văn phòng, Trưởng phòng Tổ chức cán bộ, thủ trưởng các đơn vị liên quan và ông (bà) có tên tại Điều 1 chịu trách nhiệm thi hành quyết định này.\nNơi nhận: Như Điều 3; Lưu: VT, TCCB.\nKT. CHỦ TỊCH PHÓ CHỦ TỊCH\n{signer}",
        issuer.to_uppercase()
    )
}

/// An electricity bill. The customer and the prices are the same every month.
pub fn electricity(dice: &mut Dice, company: &str, month: usize, year: usize, who: &str) -> String {
    let (old, used) = (dice.between(1000, 9000), dice.between(80, 600));
    let next = if month == 12 {
        (1, year + 1)
    } else {
        (month + 1, year)
    };
    format!(
        "TỔNG CÔNG TY ĐIỆN LỰC EVN\n{}\nHOÁ ĐƠN GIÁ TRỊ GIA TĂNG (TIỀN ĐIỆN)\nKỳ hoá đơn: tháng {month:02}/{year}\nKý hiệu: 1K{}T Số: {}\nTên khách hàng: {who}\nĐịa chỉ: Số 12 ngõ 45 đường Đội Cấn, Hà Nội\nMã khách hàng: PD01000{}\nMục đích sử dụng điện: sinh hoạt, 1 hộ dùng điện\nChỉ số mới {} chỉ số cũ {old} hệ số nhân 1\nĐiện năng tiêu thụ {used} kWh\nBậc 1 từ 0 đến 50 kWh đơn giá 1.806\nBậc 2 từ 51 đến 100 kWh đơn giá 1.866\nBậc 3 từ 101 đến 200 kWh đơn giá 2.167\nCộng tiền điện chưa thuế {}\nThuế suất GTGT 8% tiền thuế {}\nTổng cộng tiền thanh toán: {} đồng\nHạn thanh toán: {:02}/{:02}/{}\nTổng đài chăm sóc khách hàng 19001288, mã số thuế 0100101114\nQuý khách vui lòng thanh toán đúng hạn để tránh bị ngừng cung cấp điện",
        company.to_uppercase(), year % 100, dice.digits(7), 1000 + who.len(), old + used,
        dice.amount(), dice.digits(6), dice.amount(), dice.between(5, 20), next.0, next.1
    )
}

fn school(dice: &mut Dice, day: &str, who: &str, year: usize) -> Made {
    let issuer = dice.pick(&["Trường Tiểu học Hoa Mai", "Trường THCS Ánh Dương"]);
    let about = dice.pick(&[
        "GIẤY KHEN\nTặng em",
        "PHIẾU BÁO ĐIỂM\nHọ tên học sinh:",
        "GIẤY MỜI HỌP PHỤ HUYNH\nKính gửi phụ huynh em",
    ]);
    let text = format!(
        "{}\n{about} {who}\nHọc sinh lớp {}A{} năm học {year}-{}\nToán {} Tiếng Việt {} Ngoại ngữ {}\n{}\n{day}\nHIỆU TRƯỞNG\n{}",
        issuer.to_uppercase(), dice.between(1, 9), dice.between(1, 6), year + 1, dice.between(5, 10), dice.between(5, 10), dice.between(5, 10),
        dice.some(&["Đạt danh hiệu học sinh giỏi", "Giáo viên chủ nhiệm nhận xét: ngoan, chăm học", "Đề nghị phụ huynh có mặt đúng giờ", "Hạnh kiểm tốt"]), dice.person()
    );
    made(
        format!(
            "{}.jpg",
            dice.pick(&["giay khen", "hoc ba", "IMG_2041", "truong"])
        ),
        "",
        issuer,
        text,
        vec!["Học hành"],
    )
}

fn english(
    dice: &mut Dice,
    kind: &'static str,
    title: &str,
    issuer: &str,
    label: &'static str,
    lines: &[&str],
) -> Made {
    let (d, m, y) = dice.date();
    let text = format!(
        "{issuer}\n{title}\nDate: {d:02}/{m:02}/{y}\nReference: {}\nName: {}\n{}\nTotal: £{}.{:02}",
        dice.digits(8),
        dice.english_person(),
        dice.some(lines),
        dice.between(10, 900),
        dice.below(100)
    );
    made(
        format!("{} {}.pdf", kind.to_lowercase(), dice.digits(4)),
        kind,
        issuer,
        text,
        vec![label],
    )
}

/// `text` as a scanner might read it, with about `rate` of its letters read wrong: letters that
/// look alike, lost accents, words that run together or fall apart, digits that look alike.
pub fn scanned(dice: &mut Dice, text: &str, rate: f64) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if !dice.chance(rate) {
            out.push(c);
            continue;
        }
        let alike = match c {
            '0' => "O68",
            '1' => "l7I",
            '2' => "7z",
            '3' => "8",
            '5' => "6S",
            '6' => "85",
            '7' => "1",
            '8' => "36B",
            '9' => "0",
            'i' => "l1",
            'l' => "i1I",
            'n' => "rh",
            'h' => "nb",
            'u' => "ư",
            'c' => "e",
            'e' => "c",
            'a' => "o",
            'o' => "0a",
            'm' => "n",
            'g' => "q",
            't' => "f",
            ' ' => "",
            _ => "?",
        };
        match alike {
            "" => {}
            "?" => {
                let base = c.nfd().find(|c| !is_combining_mark(*c)).unwrap_or(c);
                match dice.below(4) {
                    _ if base != c => out.push(base),
                    0 => {}
                    1 => out.extend([c, ' ']),
                    _ => out.push(c),
                }
            }
            alike => {
                let choices: Vec<char> = alike.chars().collect();
                out.push(choices[dice.below(choices.len())]);
            }
        }
    }
    out
}
