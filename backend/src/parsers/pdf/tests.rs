use super::*;

#[test]
fn test_parse_paystub_deterministic() {
    let text = r#"
ACME TECH INC
EARNINGS STATEMENT
Pay Date: 11/15/2026      Period Begin: 11/01/2026      Period End: 11/15/2026

Gross Pay                          $5,250.00
Federal Income Tax                   $840.00
State Income Tax                     $262.50
Social Security                      $325.50
Medicare                              $76.13
401(k) Pre-Tax                       $525.00
HSA Pre-Tax                          $150.00
Medical                              $145.00
Employer 401(k) Match                $210.00
Net Pay                            $2,925.87
"#;
    let doc = parse_pdf_text(text, "paystub_nov.pdf", &[], None);
    assert_eq!(doc.document_kind, "paystub");
    let ps = doc.paystub.expect("paystub parsed");
    assert_eq!(ps.pay_date, "2026-11-15");
    assert_eq!(ps.gross_pay_cents, 525_000);
    assert_eq!(ps.net_pay_cents, 292_587);
    assert_eq!(ps.federal_tax_cents, 84_000);
    assert_eq!(ps.retirement_401k_cents, 52_500);
    assert_eq!(ps.hsa_cents, 15_000);
    assert_eq!(ps.employer_match_cents, 21_000);
}

#[test]
fn test_parse_ornl_two_column_paystub() {
    let text = "\
                                                           DATE PAID             EMPLOYEE NAME               SOC.SEC.NO.      PERIOD BEGIN
                                                            11/25/26    Doe, Jane                            xxx-xx-xxxx        11/01/26
Payroll Systems and Operations                  CHECK NO.     RATE/SALARY    VAC HOURS             EMPLOYEE NUMBER               PERIOD ENDING
Post Office Box 2008
Oak Ridge, TN 37831-6438                                                                      R M 03118543                          11/30/26
    EARNINGS                 HOURS    CURRENT           YEAR TO DATE            DEDUCTIONS              CURRENT            YEAR TO DATE
Reg. Pay                     173.33        9419.73            103617.03        FED Withholding               703.31              7736.41
Total gross                    0.00        9424.85            103673.35        FED Social Secu               551.10              6062.11
                                                                           FED Medicare Ta               128.89              1417.75
                                                                           PreTaxCCBasVisH               221.54              2436.94
                                                                           PreTx Delta Bas                22.92               252.12
                                                                           HealthSavings                 291.67              3208.34
                                                                           Pension Contrib               188.39              2072.34
                                                                           Roth Savings Pl               282.59              3108.49
                                                                           Net Pay                      7024.67             77271.38
STATEMENT OF EARNINGS AND DEDUCTIONS
";
    let doc = parse_pdf_text(text, "26.11 - November Paystub.pdf", &[], None);
    assert_eq!(doc.document_kind, "paystub");
    let ps = doc.paystub.expect("paystub");
    assert_eq!(ps.employer, "UT-Battelle (ORNL)");
    assert_eq!(ps.pay_date, "2026-11-25");
    assert_eq!(ps.period_start.as_deref(), Some("2026-11-01"));
    assert_eq!(ps.period_end.as_deref(), Some("2026-11-30"));
    assert_eq!(ps.gross_pay_cents, 942_485);
    assert_eq!(ps.net_pay_cents, 702_467);
    assert_eq!(ps.federal_tax_cents, 70_331);
    assert_eq!(ps.fica_tax_cents, 55_110);
    assert_eq!(ps.medicare_tax_cents, 12_889);
    assert_eq!(ps.health_insurance_cents, 24_446);
    assert_eq!(ps.hsa_cents, 29_167);
    assert_eq!(ps.retirement_401k_cents, 28_259);
    assert_eq!(ps.other_pretax_cents, 18_839);
}

#[test]
fn test_parse_uwcu_statement() {
    let text = "\
         Statement of Account
      Page: 1   Statement Date: 11/30/26
REWARDS CHECKING
790403101
             All Transactions by Date
                Date_Activity______________________________________________Amount______Balance
               10/31 Balance Forward -------------------------------------------->                          5,905.71
               11/02 ACH:KNOX UTIL BOARD -KUB PAYMNT                       182.00-                          5,723.71
               11/21 Web Branch:UWCU VISA PAYMENT XX-6196                2,030.13-                          3,693.58
               11/23 ACH:UT-BATTELLE      -PAYROLL                       7,024.67                          12,748.38
               11/30 DIVIDEND PAID                                            .26                          12,748.64
DEPOSIT ACCOUNT SUMMARY
REWARDS CHECKING                  790403101       5,392.88              .100                  2.74
             uwcu.org
";
    let doc = parse_pdf_text(text, "Personal-Statement-2026-11-30.pdf", &[], None);
    assert_eq!(doc.detected_institution.as_deref(), Some("UW Credit Union"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("3101"));
    assert_eq!(doc.suggested_account_type.as_deref(), Some("checking"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(doc.ending_balance_cents, Some(539_288));
    assert_eq!(doc.transactions.len(), 4);
    assert_eq!(doc.transactions[0].amount_cents, -18_200);
    assert!(!doc.transactions[0].is_transfer);
    assert_eq!(doc.transactions[1].amount_cents, -203_013);
    assert!(doc.transactions[1].is_transfer);
    assert_eq!(doc.transactions[2].amount_cents, 702_467);
    assert_eq!(doc.transactions[3].amount_cents, 26);
}

#[test]
fn test_parse_uwcu_visa_credit_card_statement() {
    let nov_text = "\
      JANE DOE                                                                  Account Number: XXXX XXXX XXXX 5849
         ACCOUNT SUMMARY                                                        PAYMENT INFORMATION
        Credit Limit                                      $24,000.00            New Balance                    $4,872.53
        Statement Closing Date                     November 24, 2026            Payment Due Date       December 21, 2026
        Previous Balance                                   $2,030.13
        = New Balance                                      $4,872.53
         Or Visit: www.uwcu.org
       TRANSACTIONS
         Tran        Post
         Date        Date     Reference Number               Transaction Description                              Amount
        11/04       11/05      2479338N402KSZSTK             Scooters Coffee  877-4947004 TN                        8.08
        11/19       11/19      7482049NK00XTMJGK             BALANCE TRANSFER          *                        3,300.00
        11/21       11/21      7482049NN00XS07GP             PAYMENT - THANK YOU                               -2,030.13
        11/23       11/24      7469216NPBPZDBK2J             AMAZON MKTPLACE PMTS Amzn.com/bil CREDIT             -10.91
                                                             INTEREST CHARGED
        11/19       11/19                                    BALANCE TRANSFER FEE *INTEREST CHARGE*                99.00
        11/24       11/24                                    Interest Charge on Purchases                           0.00
        11/24       11/24                                    Interest Charge on Cash Advances                       0.00
      5978   KWH   001   PAGE 1 of 3   SIGA   O1AB5978
";
    let doc = parse_pdf_text(
        nov_text,
        "VisaSignatureRewardsCardAccountnumberendingin6196XXX6196-2026-11-24.pdf",
        &[],
        None,
    );
    assert_eq!(doc.document_kind, "statement");
    assert_eq!(doc.detected_institution.as_deref(), Some("UW Credit Union"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("5849"));
    assert_eq!(doc.suggested_account_name.as_deref(), Some("UWCU Visa Signature"));
    assert_eq!(doc.suggested_account_type.as_deref(), Some("credit_card"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-11-24"));
    assert_eq!(doc.ending_balance_cents, Some(487_253));
    assert_eq!(doc.transactions.len(), 5); // Two $0.00 interest rows skipped

    // Purchase -> negative expense with reference ID
    assert_eq!(doc.transactions[0].tx_date, "2026-11-04");
    assert_eq!(doc.transactions[0].post_date.as_deref(), Some("2026-11-05"));
    assert_eq!(doc.transactions[0].amount_cents, -808);
    assert_eq!(
        doc.transactions[0].external_tx_id.as_deref(),
        Some("2479338N402KSZSTK")
    );
    assert!(!doc.transactions[0].is_transfer);

    // Balance transfer principal -> negative transfer
    assert_eq!(doc.transactions[1].amount_cents, -330_000);
    assert!(doc.transactions[1].is_transfer);

    // Card payment -> positive transfer
    assert_eq!(doc.transactions[2].amount_cents, 203_013);
    assert!(doc.transactions[2].is_transfer);

    // Merchant refund -> positive non-transfer
    assert_eq!(doc.transactions[3].amount_cents, 1_091);
    assert!(!doc.transactions[3].is_transfer);

    // Balance transfer fee -> negative non-transfer expense
    assert_eq!(doc.transactions[4].amount_cents, -9_900);
    assert!(!doc.transactions[4].is_transfer);

    // January statement: December dates roll back to previous year (2025)
    let jan_text = "\
      JANE DOE                                                                  Account Number: XXXX XXXX XXXX 5849
        Credit Limit                                      $24,000.00            New Balance                      $235.10
        Statement Closing Date                      January 25, 2026            Payment Due Date       February 21, 2026
        = New Balance                                        $235.10
         Or Visit: www.uwcu.org
        12/27       12/28      7457712B94D1LRKG3             COFFEE ROASTERS BERLIN                                14.50
        01/10       01/12      2444500DN2XADQ0TF             KROGER #549 KNOXVILLE TN                              82.40
";
    let d_jan = parse_pdf_text(
        jan_text,
        "VisaSignatureRewardsCardAccountnumberendingin6196XXX6196-2026-01-25.pdf",
        &[],
        None,
    );
    assert_eq!(d_jan.statement_date.as_deref(), Some("2026-01-25"));
    assert_eq!(d_jan.transactions.len(), 2);
    assert_eq!(d_jan.transactions[0].tx_date, "2025-12-27");
    assert_eq!(d_jan.transactions[0].post_date.as_deref(), Some("2025-12-28"));
    assert_eq!(d_jan.transactions[1].tx_date, "2026-01-10");
    assert_eq!(d_jan.transactions[1].post_date.as_deref(), Some("2026-01-12"));
}

#[test]
fn test_parse_amex_platinum_statement() {
    let text = "\
       Platinum Card®
       Screen Reader Optimized version
Prepared for
JANE DOE
Account Ending 0-61007
Closing Date 01/23/26

Payment Summary
New Balance                                                 $1,370.70
Minimum Payment Due                                         $40.00

Account Summary
Pay In Full
Previous Balance                             $28.20
Equals New Balance                           $0.00

Account Total
Previous Balance                         $2,900.08
Equals New Balance                       $1,370.70

Visit www.americanexpress.com/pbc

Payments Details
*Indicates posting date
Date           Description                                                          Type              Amount
01/08/26*      AUTOPAY PAYMENT RECEIVED - THANK YOU                                                  -$2,044.43
01/20/26*      ELECTRONIC PAYMENT RECEIVED-THANK                                                     -$1,000.00

Credits Details
Date           Description                                                          Type              Amount
12/27/25*      AMEX Airline Fee Reimbursement                                       Pay Over Time      -$73.00
01/07/26       Platinum Hotel Credit                                                Pay Over Time     -$300.00

New Charges Details
Date       Description                                             Type            Foreign Spend     Amount
01/03/26   WIZZ AIR HUNGARY KFT BUDAPEST HU                        Pay Over Time        11,357.00     $34.82
01/07/26   LIDL 3758 FALKENSEE DE                                  Pay Over Time            29,26     $34.35
01/19/26   GOOGLE *FI 77PX63 G.CO/HELPPAY# CA                      Pay Over Time                      $96.72

Fees
01/23/26   ANNUAL MEMBERSHIP FEE                                   Pay Over Time                     $695.00
Total Fees for this Period                                                                           $695.00

Interest Charged
Total Interest Charged for this Period                                                                 $0.00

About Trailing Interest
";
    let doc = parse_pdf_text(text, "AmEx-Statement-2026-01-23.pdf", &[], None);
    assert_eq!(doc.document_kind, "statement");
    assert_eq!(doc.parser_used, "American Express Statement Parser");
    assert_eq!(doc.detected_institution.as_deref(), Some("American Express"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("1007"));
    assert_eq!(
        doc.suggested_account_name.as_deref(),
        Some("American Express Platinum")
    );
    assert_eq!(doc.suggested_account_type.as_deref(), Some("credit_card"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-01-23"));
    assert_eq!(doc.ending_balance_cents, Some(137_070)); // NOT $0.00 from Pay In Full sub-bucket
    assert_eq!(doc.transactions.len(), 8);

    // Asterisk-dated payments captured & marked as transfers
    assert_eq!(doc.transactions[0].tx_date, "2026-01-08");
    assert_eq!(doc.transactions[0].amount_cents, 204_443);
    assert!(doc.transactions[0].is_transfer);

    assert_eq!(doc.transactions[1].tx_date, "2026-01-20");
    assert_eq!(doc.transactions[1].amount_cents, 100_000);
    assert!(doc.transactions[1].is_transfer);

    // Asterisk-dated credit captured, non-transfer, clean description without "Pay Over Time"
    assert_eq!(doc.transactions[2].tx_date, "2025-12-27");
    assert_eq!(doc.transactions[2].amount_cents, 7_300);
    assert!(!doc.transactions[2].is_transfer);
    assert_eq!(doc.transactions[2].raw_description, "AMEX Airline Fee Reimbursement");

    assert_eq!(doc.transactions[3].amount_cents, 30_000);
    assert_eq!(doc.transactions[3].raw_description, "Platinum Hotel Credit");

    // Foreign spend (HUF 11,357.00 -> $34.82 USD, EUR 29,26 -> $34.35 USD) uses USD, not foreign currency!
    assert_eq!(doc.transactions[4].amount_cents, -3_482);
    assert_eq!(
        doc.transactions[4].raw_description,
        "WIZZ AIR HUNGARY KFT BUDAPEST HU"
    );
    assert_eq!(doc.transactions[5].amount_cents, -3_435);
    assert_eq!(doc.transactions[5].raw_description, "LIDL 3758 FALKENSEE DE");
    assert_eq!(doc.transactions[6].amount_cents, -9_672);
    assert_eq!(
        doc.transactions[6].raw_description,
        "GOOGLE *FI 77PX63 G.CO/HELPPAY# CA"
    );

    // Annual membership fee parsed as negative expense
    assert_eq!(doc.transactions[7].amount_cents, -69_500);
    assert!(!doc.transactions[7].is_transfer);
    assert_eq!(doc.transactions[7].raw_description, "ANNUAL MEMBERSHIP FEE");
}

#[test]
fn test_parse_m1_hysa_and_investments_and_schwab() {
    let hysa = "\
Statement period: 11/01/2026 to 11/30/2026
Account number: XXXXXXX4410
Account: M1 Cash Account
Closing balance                                     $10,035.56
M1: The Finance Super App®
Activity
Date          Description                         Amount    Date         Description                          Amount
2026-11-02    Instant transfer from M1 Borrow   $2,000.00   2026-11-30   Interest application                  $27.15
Terms and conditions
";
    let d_hysa = parse_pdf_text(hysa, "M1 HYSA.pdf", &[], None);
    assert_eq!(d_hysa.detected_institution.as_deref(), Some("M1 Finance"));
    assert_eq!(d_hysa.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(d_hysa.ending_balance_cents, Some(1_003_556));
    assert_eq!(d_hysa.transactions.len(), 2);
    assert_eq!(d_hysa.transactions[0].amount_cents, 200_000);
    assert!(d_hysa.transactions[0].is_transfer);
    assert_eq!(d_hysa.transactions[1].amount_cents, 2_715);

    let schwab = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $15,086.01
Schwab Retirement Plan Services, Inc.
";
    let d_schwab = parse_pdf_text(schwab, "Schwab 401k.pdf", &[], None);
    assert_eq!(d_schwab.document_kind, "balance_statement");
    assert_eq!(d_schwab.detected_institution.as_deref(), Some("Charles Schwab"));
    assert_eq!(d_schwab.statement_date.as_deref(), Some("2026-09-30"));
    assert_eq!(d_schwab.ending_balance_cents, Some(1_508_601));

    let apex = "\
APEX CLEARING CORPORATION
November 1, 2026 - November 30, 2026
ACCOUNT NUMBER                 5MH-23719-10 RR NMA
APEX C/F ROTH IRA
M1 FINANCE
Total Equity Holdings                           $75,111.97                       $73,585.56
";
    let d_apex = parse_pdf_text(apex, "M1 Roth.pdf", &[], None);
    assert_eq!(d_apex.document_kind, "balance_statement");
    assert_eq!(d_apex.detected_institution.as_deref(), Some("M1 Finance"));
    assert_eq!(d_apex.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(d_apex.ending_balance_cents, Some(7_358_556));
    assert_eq!(d_apex.suggested_account_name.as_deref(), Some("M1 Roth IRA"));
}

#[test]
fn test_parse_credit_card_statement_layout() {
    let text = r#"
JPMORGAN CHASE BANK
Account Number: XXXX-XXXX-XXXX-4821
Statement Closing Date: 11/25/2026
New Balance: $1,342.18
Credit Limit: $15,000.00

PAYMENTS AND CREDITS
11/05   PAYMENT THANK YOU - WEB                                  -1,100.00

PURCHASES
11/07   TRADER JOE'S #412                                            88.42
11/12   CON EDISON ELECTRIC                                         142.10
"#;
    let doc = parse_pdf_text(text, "chase_nov.pdf", &[], None);
    assert_eq!(doc.document_kind, "statement");
    assert_eq!(doc.detected_institution.as_deref(), Some("JPMorgan Chase"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("4821"));
    assert_eq!(doc.ending_balance_cents, Some(134_218));
    assert_eq!(doc.transactions.len(), 3);
    assert_eq!(doc.transactions[0].amount_cents, 110_000);
    assert_eq!(doc.transactions[1].amount_cents, -8_842);
    assert_eq!(doc.transactions[2].amount_cents, -14_210);
}

#[test]
fn test_parse_monthly_utility_bill() {
    let text = r#"
Metro Electric & Power
Account Number: ****9012
Billing Period: 10/15/2026 - 11/14/2026
Payment Due Date: 12/05/2026
Electric Service Usage: 642 kWh
Total Amount Due: $138.74
"#;
    let doc = parse_pdf_text(text, "electric_nov.pdf", &[], None);
    assert_eq!(doc.document_kind, "bill");
    let bill = doc.bill.expect("bill parsed");
    assert_eq!(bill.amount_due_cents, 13_874);
    assert_eq!(bill.due_date.as_deref(), Some("2026-12-05"));
}

#[test]
fn test_parse_pennymac_mortgage_statement() {
    let text = "\
Web: PENNYMAC.COM
Mortgage Activity Statement
Statement Date: December 6, 2026
Loan Number: 8209310294
Payment Due Date: January 1, 2027
Amount Due: $2,649.67
Explanation of Amount Due
Contractual Amount Due
Principal: $444.29
Interest: $1,876.34
Escrow (Taxes and Insurance): $329.04
Regular Monthly Payment: $2,649.67
Unpaid Principal Balance: $375,893.97
Escrow Balance: $1,603.73
Interest Rate: 5.990%
Past Payments Breakdown          As of Last Stmt          Paid Year to Date
Principal:                              $442.09                 $5,162.48
Interest:                            $1,878.54                 $22,685.08
Escrow (Taxes & Insurance):             $329.04                 $4,197.92
";
    let doc = parse_pdf_text(text, "Mortgage Statement - December 2026.pdf", &[], None);
    assert_eq!(doc.document_kind, "mortgage");
    assert_eq!(doc.detected_institution.as_deref(), Some("PennyMac"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("0294"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-12-06"));
    assert_eq!(doc.ending_balance_cents, Some(37_589_397));
    let m = doc.mortgage.expect("mortgage parsed");
    assert_eq!(m.unpaid_principal_cents, 37_589_397);
    assert_eq!(m.escrow_balance_cents, 160_373);
    assert_eq!(m.interest_rate_millipct, 5990);
    assert_eq!(m.payment_due_cents, 264_967);
    assert_eq!(m.principal_due_cents, 44_429);
    assert_eq!(m.interest_due_cents, 187_634);
    assert_eq!(m.escrow_due_cents, 32_904);
    assert_eq!(m.ytd_principal_cents, 516_248);
    assert_eq!(m.ytd_interest_cents, 2_268_508);
    assert_eq!(m.ytd_escrow_cents, 419_792);
}

#[test]
fn test_parse_w2_and_1040() {
    let w2_text = "\
Form W-2 Wage and Tax Statement 2025
Employer's name, address, and ZIP code
UT-Battelle LLC
1 Wages, tips, other compensation   112,500.00
2 Federal income tax withheld        11,420.00
3 Social security wages             115,000.00
4 Social security tax withheld        7,130.00
5 Medicare wages and tips           115,000.00
6 Medicare tax withheld               1,667.50
12a AA 3,400.00
12b W 4,150.00
";
    let d_w2 = parse_pdf_text(w2_text, "2025 W2.pdf", &[], None);
    assert_eq!(d_w2.document_kind, "w2");
    let w2 = d_w2.w2.expect("w2 parsed");
    assert_eq!(w2.tax_year, 2025);
    assert_eq!(w2.box1_wages_cents, 11_250_000);
    assert_eq!(w2.box2_fed_tax_cents, 1_142_000);
    assert_eq!(w2.box12_401k_roth_cents, 340_000);
    assert_eq!(w2.box12_hsa_cents, 415_000);

    // Standard 4-up IRS W-2 layout (paired boxes with values on line below)
    let w2_4up = "\
1 Wages, tips, other compensation                     2 Federal Income tax withheld                              1 Wages, tips, other compensation                     2 Federal Income tax withheld
                                  100164.99                                                   7942.80                                              100164.99                                               7942.80
3 Social security wages                               4 Social security tax withheld                             3 Social security wages                               4 Social security tax withheld
                                  100164.99                                                   6210.23                                              100164.99                                               6210.23
5 Medicare wages and tips                             6 Medicare tax withheld                                    5 Medicare wages and tips                             6 Medicare tax withheld
                                  100164.99                                                   1452.39                                              100164.99                                               1452.39
c Employer's name, address, and ZIP code                                                                         c Employer's name, address, and ZIP code

            UT-Battelle, LLC                                                                                                 UT-Battelle, LLC
11 Nonqualified plans                                 12a See instructions for box 12                            11 Nonqualified plans                                 12a See instructions for box 12
                                                           DD                                18373.32                                                                     DD                              18373.32
                                                          W                                    6000.00                                                                    W                                6000.00
                                                          AA                                   3226.20                                                                    AA                               3226.20
e Employee's first name and initial       Last name                                        Suff.
            JANE D DOE
16 State wages, tips, etc.                            19 Local income tax
17 State income tax                                   20 Locality name
W-2 Wage and Tax Statement 2025
";
    let d_4up = parse_pdf_text(w2_4up, "W2 ORNL - 2025.pdf", &[], None);
    assert_eq!(d_4up.document_kind, "w2");
    let w2_4 = d_4up.w2.expect("4up w2 parsed");
    assert_eq!(w2_4.tax_year, 2025);
    assert_eq!(w2_4.employer, "UT-Battelle, LLC");
    assert_eq!(w2_4.employee_name, "JANE D DOE");
    assert_eq!(w2_4.box1_wages_cents, 10_016_499);
    assert_eq!(w2_4.box2_fed_tax_cents, 794_280);
    assert_eq!(w2_4.box3_ss_wages_cents, 10_016_499);
    assert_eq!(w2_4.box4_ss_tax_cents, 621_023);
    assert_eq!(w2_4.box5_medicare_wages_cents, 10_016_499);
    assert_eq!(w2_4.box6_medicare_tax_cents, 145_239);
    assert_eq!(w2_4.box12_health_cents, 1_837_332);
    assert_eq!(w2_4.box12_hsa_cents, 600_000);
    assert_eq!(w2_4.box12_401k_roth_cents, 322_620);
    assert_eq!(w2_4.box12_401k_trad_cents, 0);
    assert_eq!(w2_4.box16_state_wages_cents, 0);
    assert_eq!(w2_4.box17_state_tax_cents, 0);

    let f1040_text = "\
Form 1040 U.S. Individual Income Tax Return 2025
[X] Married filing jointly
9  Add lines 1z through 8. This is your total income      148,200
11 Subtract line 10 from line 9. This is your adjusted gross income  144,050
12 Standard deduction or itemized deductions               30,000
15 Subtract line 14 from line 11. This is your taxable income        114,050
24 Add lines 22 and 23. This is your total tax             15,410
33 Add lines 25d, 26, and 32. These are your total payments          16,800
34 If line 33 is more than line 24, amount you overpaid     1,390
";
    let d_1040 = parse_pdf_text(f1040_text, "2025 Tax Return.pdf", &[], None);
    assert_eq!(d_1040.document_kind, "tax_return");
    let tr = d_1040.tax_return.expect("1040 parsed");
    assert_eq!(tr.tax_year, 2025);
    assert_eq!(tr.filing_status, "married_filing_jointly");
    assert_eq!(tr.total_income_cents, 14_820_000);
    assert_eq!(tr.agi_cents, 14_405_000);
    assert_eq!(tr.taxable_income_cents, 11_405_000);
    assert_eq!(tr.total_tax_cents, 1_541_000);
    assert_eq!(tr.refund_cents, 139_000);
    assert_eq!(tr.deduction_type, "standard");
}

#[test]
fn test_parse_irs_official_form_1040_2024_and_2025_layouts() {
    // 2024 IRS Form 1040 layout: trailing decimal dots, repeated line codes, blank line 34/35a,
    // wrapped 2-line Line 37 (Amount You Owe), plus attached Form 8889 noise.
    let irs_2024 = "\
 Form   1040 U.S. Individual Income Tax Return 2024
 Filing Status               Single                                            Head of household (HOH)
                       X Married filing jointly (even if only one had income)
 one box.                    Married filing separately (MFS)                   Qualifying surviving spouse (QSS)
   9   Add lines 1z, 2b, 3b, 4b, 5b, 6b, 7, and 8. This is your total income . . . . . . .    9      152,400.
  11   Subtract line 10 from line 9. This is your adjusted gross income . . . . . . . . .    11      152,400.
  12   Standard deduction or itemized deductions (from Schedule A) . . . . . . . . . . . .   12       29,200.
  15   Subtract line 14 from line 11. If zero or less, enter -0-. This is your taxable income . 15   123,200.
 For Disclosure, Privacy Act, and Paperwork Reduction Act Notice, see separate instructions. Form 1040 (2024)
 Form 1040 (2024)   JANE DOE & JOHN DOE                                                        Page 2
  24   Add lines 22 and 23. This is your total tax . . . . . . . . . . . . . . . . . . . .   24       17,850.
  33   Add lines 25d, 26, and 32. These are your total payments . . . . . . . . . . . . . .  33       16,100.
 Refund   34   If line 33 is more than line 24, subtract line 24 from line 33. This is the amount you overpaid . . 34
      35a  Amount of line 34 you want refunded to you. If Form 8888 is attached, check here . . . 35a
 Amount   37   Subtract line 33 from line 24. This is the amount you owe.
 You Owe       For details on how to pay, go to www.irs.gov/Payments or see instructions . . . . 37     1,750.
 Go to www.irs.gov/Form1040 for instructions and the latest information. Form 1040 (2024)
 Form 8889
 Attach to Form 1040, 1040-SR, or 1040-NR.
   9   Employer contributions made to your HSAs for 2024 . . . . . . . . 9   4,500.
  11   Add lines 9 and 10 . . . . . . . . . . . . . . . . . . . . . . . 11   4,500.
";
    let d24 = parse_pdf_text(
        irs_2024,
        "2024_FEDERAL_RETURN_2026-12-15_12345.pdf",
        &[],
        None,
    );
    assert_eq!(d24.document_kind, "tax_return");
    let tr24 = d24.tax_return.expect("2024 1040 parsed");
    assert_eq!(tr24.tax_year, 2024);
    assert_eq!(tr24.filing_status, "married_filing_jointly");
    assert_eq!(tr24.deduction_type, "standard");
    assert_eq!(tr24.total_income_cents, 15_240_000);
    assert_eq!(tr24.agi_cents, 15_240_000);
    assert_eq!(tr24.deduction_cents, 2_920_000);
    assert_eq!(tr24.taxable_income_cents, 12_320_000);
    assert_eq!(tr24.total_tax_cents, 1_785_000);
    assert_eq!(tr24.total_payments_cents, 1_610_000);
    assert_eq!(tr24.refund_cents, 0);
    assert_eq!(tr24.amount_owed_cents, 175_000);

    // 2025 IRS Form 1040 layout: Line 11a/11b AGI, Line 12e Standard Deduction, Refund on 34/35a,
    // 0. on wrapped Line 37, plus attached Schedule 3 noise.
    let irs_2025 = "\
   1040 U.S. Individual Income Tax Return 2025
 Filing Status               Single                                            Head of household (HOH)
                       X Married filing jointly (even if only one had income)   Qualifying surviving spouse (QSS)
   9   Add lines 1z, 2b, 3b, 4b, 5b, 6b, 7a, and 8. This is your total income . . . . . . .   9      120,500.
  11a  Subtract line 10 from line 9. This is your adjusted gross income . . . . . . . . . .  11a     120,500.
 Form 1040 (2025)   JANE DOE & JOHN DOE                                                        Page 2
  11b  Amount from line 11a (adjusted gross income) . . . . . . . . . . . . . . . . . . . .  11b 120,500.
   e   Standard deduction or itemized deductions (from Schedule A) . . . . . . . . . . . .   12e      31,500.
  15   Subtract line 14 from line 11b. If zero or less, enter -0-. This is your taxable income . 15   89,000.
  24   Add lines 22 and 23. This is your total tax . . . . . . . . . . . . . . . . . . . .   24        8,100.
  33   Add lines 25d, 26, and 32. These are your total payments . . . . . . . . . . . . . .  33        9,950.
 Refund   34   If line 33 is more than line 24, subtract line 24 from line 33. This is the amount you overpaid . . 34   1,850.
      35a  Amount of line 34 you want refunded to you. If Form 8888 is attached, check here . . . 35a  1,850.
 Amount   37   Subtract line 33 from line 24. This is the amount you owe.
 You Owe       For details on how to pay, go to www.irs.gov/Payments or see instructions . . . . 37       0.
 Go to www.irs.gov/Form1040 for instructions and the latest information. Form 1040 (2025)
 SCHEDULE 3
 (Form 1040)
 Attach to Form 1040, 1040-SR, or 1040-NR.
   8   Add lines 1 through 4 . . . . . . . 8   4.
  12   Credit for federal tax on fuels . . . 12
";
    let d25 = parse_pdf_text(
        irs_2025,
        "FEDERAL_RETURN_2026-12-15.pdf",
        &[],
        None,
    );
    assert_eq!(d25.document_kind, "tax_return");
    let tr25 = d25.tax_return.expect("2025 1040 parsed");
    assert_eq!(tr25.tax_year, 2025);
    assert_eq!(tr25.filing_status, "married_filing_jointly");
    assert_eq!(tr25.deduction_type, "standard");
    assert_eq!(tr25.total_income_cents, 12_050_000);
    assert_eq!(tr25.agi_cents, 12_050_000);
    assert_eq!(tr25.deduction_cents, 3_150_000);
    assert_eq!(tr25.taxable_income_cents, 8_900_000);
    assert_eq!(tr25.total_tax_cents, 810_000);
    assert_eq!(tr25.total_payments_cents, 995_000);
    assert_eq!(tr25.refund_cents, 185_000);
    assert_eq!(tr25.amount_owed_cents, 0);
}

#[test]
fn test_parse_investment_statements_holdings_and_performance() {
    // 1. M1 Individual Brokerage with margin cash, dividends, transfer out, and holdings + instrument names
    let m1_brok = "\
Statement period: 11/01/2026 to 11/30/2026
Account number: XXXX7413
Account: M1 Individual Brokerage Account
Description                      Last period      Current period              Change
Cash                              $(891.08)          $(2,882.86)          $(1,991.78)
Equities                        $11,553.82          $11,306.58              $(247.24)
Total portfolio                 $10,662.74           $8,423.72           $(2,239.02)
  Paid dividends                                          $4.73             $168.04
  Substitute payments                                     $4.21               $37.77
  Fully paid lending proceeds                             $0.05                $0.38
  Margin interest                                        $(0.77)              $(0.77)
   VANGUARD SPECIALIZ…        P/L $390.01        VANGUARD TAX-MANAG…       P/L $245.65      Securities purchased                                    $0.00           $(1,196.39)
  Transfer out                                       $(2,000.00)          $(2,000.00)
M1: The Finance Super App®
\x0c
Total portfolio
 Symbol                           Quantity     Price   Market value   Cost basis           Unrealized P/L
 VOO                               7.31311   $672.84     $4,920.55    $3,483.04               $1,437.51
 VEA                              13.24861    $67.03       $888.05      $642.40                 $245.65
 VNQ                               1.49371    $95.15       $142.13      $135.16                    $6.97
 BNDX                              0.36117    $47.73        $17.24       $19.15                  $(1.91)
 Total                                                  $5,967.97     $4,279.75               $1,688.22

Positions held
 Symbol                           Quantity     Price   Market value
 VOO                               7.31311   $672.84     $4,920.55

Financial instrument information
 Symbol                             Share class   Description                                       Exchange
 VOO                                -             VANGUARD INDEX FDS S&P 500 ETF SHS                ARCA
 VEA                                Class A       VANGUARD TAX-MANAGED FDS VAN FTSE DEV MKT         ARCA
 VNQ                                -             VANGUARD INDEX FDS REAL ESTATE ETF                ARCA
 BNDX                               -             VANGUARD CHARLOTTE FDS TOTAL INT BD ETF           NASD
Terms and conditions
";
    let d_m1 = parse_pdf_text(m1_brok, "M1 Investment - Nov 2026.pdf", &[], None);
    assert_eq!(d_m1.document_kind, "balance_statement");
    let inv = d_m1.investment_statement.expect("M1 investment statement");
    assert_eq!(inv.period_start.as_deref(), Some("2026-11-01"));
    assert_eq!(inv.statement_date, "2026-11-30");
    assert_eq!(inv.beginning_balance_cents, 1_066_274);
    assert_eq!(inv.ending_balance_cents, 842_372);
    assert_eq!(inv.cash_balance_cents, -288_286);
    assert_eq!(inv.securities_value_cents, 1_130_658);
    assert_eq!(inv.dividends_cents, 899); // 4.73 + 4.21 + 0.05
    assert_eq!(inv.ytd_dividends_cents, 20_619); // 168.04 + 37.77 + 0.38
    assert_eq!(inv.fees_cents, 77);
    assert_eq!(inv.net_transfers_cents, -200_000);
    assert_eq!(inv.gain_loss_cents, -23_902); // 8423.72 - 10662.74 - (-2000.00)
    assert_eq!(inv.holdings.len(), 4);
    assert_eq!(inv.holdings[0].symbol, "VOO");
    assert_eq!(inv.holdings[0].name, "VANGUARD INDEX FDS S&P 500 ETF SHS");
    assert_eq!(inv.holdings[0].asset_class, "us_equity");
    assert_eq!(inv.holdings[0].market_value_cents, 492_055);
    assert_eq!(inv.holdings[0].cost_basis_cents, Some(348_304));
    assert_eq!(inv.holdings[0].unrealized_gain_cents, Some(143_751));
    assert_eq!(inv.holdings[1].asset_class, "intl_equity");
    assert_eq!(inv.holdings[2].asset_class, "real_estate");
    assert_eq!(inv.holdings[3].asset_class, "fixed_income");
    assert_eq!(inv.holdings[3].unrealized_gain_cents, Some(-191));

    // 2. Apex Clearing / M1 Roth IRA with C + O merged shares, vertical margin watermark, and IRS Page 12
    let apex_ira = "\
APEX CLEARING CORPORATION
November 1, 2026 - November 30, 2026
ACCOUNT NUMBER                 5MH-23719-10 RR NMA
APEX C/F ROTH IRA
M1 FINANCE
    Cash account                                              $3.64                         $26.82
    Securities                                         75,108.33                       73,558.74
    Total Equity Holdings                           $75,111.97                       $73,585.56
    Dividends                                               $19.26                        $847.63
    Substitute payments                                       $3.87                         $52.40
\x0c
    E QU I T I E S / OPT I O N S
    INVESCO DB COMMODITY INDEX            DBC       C                    9.95901   $29.37    $292.50       $334.72         -13%                   .397%
      TRACKING FD UNIT
    VANGUARD INTERMEDIATE TERM            BIV       C                    0.43809    74.22      32.52          32.59         <-1            1       .044
      BOND ETF
      Estimated Yield = 3.07%
I   VANGUARD S&P 500 ETF                  VOO       C                   15.21611   672.84   10,238.01    10,572.31           -3          113     13.913
      Estimated Yield = 1.10%
    VANGUARD INTERMEDIATE TERM            BIV       O                    3          74.22     222.66         223.17         <-1           10       .303
      BOND ETF
      Estimated Yield = 4.49%
    Total Equities                                                                        $10,785.69                                    $124     14.657%
\x0c
    CONTRIBUTION 2026                                                 2,100.00
    FAIR MARKET VALUE - 12/31/25                                     65,632.62
";
    let d_apex = parse_pdf_text(apex_ira, "M1 Roth IRA - Nov 2026.pdf", &[], None);
    let ainv = d_apex.investment_statement.expect("Apex investment statement");
    assert_eq!(ainv.beginning_balance_cents, 7_511_197);
    assert_eq!(ainv.ending_balance_cents, 7_358_556);
    assert_eq!(ainv.cash_balance_cents, 2_682);
    assert_eq!(ainv.dividends_cents, 2_313);
    assert_eq!(ainv.ytd_dividends_cents, 90_003);
    assert_eq!(ainv.ytd_employee_contributions_cents, 210_000);
    assert_eq!(ainv.prior_year_end_value_cents, Some(6_563_262));
    assert_eq!(ainv.gain_loss_cents, -152_641);
    assert_eq!(ainv.ytd_gain_loss_cents, 7_358_556 - 6_563_262 - 210_000);
    // DBC, BIV (merged C+O!), VOO -> 3 unique holdings
    assert_eq!(ainv.holdings.len(), 3);
    assert_eq!(ainv.holdings[0].symbol, "DBC");
    assert_eq!(ainv.holdings[0].asset_class, "commodities");
    assert_eq!(ainv.holdings[1].symbol, "BIV");
    assert_eq!(ainv.holdings[1].asset_class, "fixed_income");
    assert_eq!(ainv.holdings[1].market_value_cents, 3_252 + 22_266);
    assert_eq!(ainv.holdings[1].est_annual_income_cents, Some(1_100));
    assert_eq!(ainv.holdings[2].symbol, "VOO");
    assert_eq!(ainv.holdings[2].est_annual_income_cents, Some(11_300));
    assert_eq!(ainv.holdings[2].yield_bps, Some(110));

    // 3. Charles Schwab Workplace 401(k) Statement with employer match, vested balance & funds
    let schwab_401k = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $15,086.01
Change in Plan Account Value
                                                 This Period               This Year
Beginning Value                                 $13,685.91                $9,861.40
Your Contributions                                  847.77                 2,543.31
Employer Contributions                                423.90                1,271.70
Individual Transaction Fees*                             0.00                    0.00
Plan Administration and Other                          (6.50)                 (22.50)
Gain/Loss/Net Income                                134.93                1,432.10
Ending Value                                    $15,086.01              $15,086.01
Vested Amount                                   $10,124.56
Schwab Retirement Plan Services, Inc.
\x0c
Asset Allocation and Account Value
STOCKS & STOCK FUNDS                            95%
Large Company                                   75%
ORNL Equity Index Non-Lendable Unit                           873.0030        $13.08              $11,417.22
International / Global                          10%
ORNL MSCI ACWI ex-U.S. Index Non-Le                           118.9880        $13.14                $1,563.14
BONDS & BOND FUNDS                                2%
ORNL U.S. Debt Index Non-Lendable U                             24.3560       $10.15                  $247.33
CAPITAL PRESERVATION FUNDS                        3%
Invesco Stable Value Fund                                     128.0010          $3.00                 $383.87
TOTAL ACCOUNT VALUE                            100%                                               $15,086.01
";
    let d_schwab = parse_pdf_text(schwab_401k, "Schwab 401k - Sep 2026.pdf", &[], None);
    let sinv = d_schwab.investment_statement.expect("Schwab 401k statement");
    assert_eq!(sinv.period_start.as_deref(), Some("2026-07-01"));
    assert_eq!(sinv.statement_date, "2026-09-30");
    assert_eq!(sinv.beginning_balance_cents, 1_368_591);
    assert_eq!(sinv.prior_year_end_value_cents, Some(986_140));
    assert_eq!(sinv.employee_contributions_cents, 84_777);
    assert_eq!(sinv.ytd_employee_contributions_cents, 254_331);
    assert_eq!(sinv.employer_contributions_cents, 42_390);
    assert_eq!(sinv.ytd_employer_contributions_cents, 127_170);
    assert_eq!(sinv.fees_cents, 650);
    assert_eq!(sinv.gain_loss_cents, 13_493);
    assert_eq!(sinv.ytd_gain_loss_cents, 143_210);
    assert_eq!(sinv.ending_balance_cents, 1_508_601);
    assert_eq!(sinv.vested_balance_cents, Some(1_012_456));
    assert_eq!(sinv.holdings.len(), 4);
    assert_eq!(sinv.holdings[0].symbol, "ORNL-EQ");
    assert_eq!(sinv.holdings[0].asset_class, "us_equity");
    assert_eq!(sinv.holdings[1].symbol, "ORNL-ACWI");
    assert_eq!(sinv.holdings[1].asset_class, "intl_equity");
    assert_eq!(sinv.holdings[2].symbol, "ORNL-DEBT");
    assert_eq!(sinv.holdings[2].asset_class, "fixed_income");
    assert_eq!(sinv.holdings[3].symbol, "STABLE-VAL");
    assert_eq!(sinv.holdings[3].asset_class, "cash");
}

#[test]
fn test_forced_balance_statement_kind_is_preserved_even_with_garbled_pdf_text() {
    use crate::parsers::filename::parse_filename_hints;

    let garbled_m1 = "\
State4ent
Sophisticated wealth building, simplified.
200 N LaSalle St, Suite 810, Chicago, IL 60601   Statement period: 01X01X2026 to 01X31X2026
Account: F1 InviBivual k9oAe9age Hccount
Total portfolio   $99\u{e07a},,\u{e093}55\u{e076}75
";

    // 1. Explicitly forcing balance_statement MUST keep document_kind == "balance_statement"
    let forced_bal = parse_pdf_text(
        garbled_m1,
        "Samuel M1 Investment - 2026-01.pdf",
        &[],
        Some("balance_statement"),
    );
    assert_eq!(forced_bal.document_kind, "balance_statement");
    assert!(forced_bal.transactions.is_empty());

    // 2. Auto-detecting with filename hints on an Investment filename with 0 transactions also selects balance_statement
    let mut auto_bal = parse_pdf_text(
        garbled_m1,
        "Samuel M1 Investment - 2026-01.pdf",
        &[],
        None,
    );
    let hints = parse_filename_hints("Samuel M1 Investment - 2026-01.pdf");
    auto_bal.apply_filename_hints(&hints);
    assert_eq!(auto_bal.document_kind, "balance_statement");

    // 3. Explicitly forcing statement on a balance-only text MUST keep document_kind == "statement"
    let balance_only = "Account Summary\nStatement Date: 01/31/2026\nEnding Balance: $12,345.67\n";
    let forced_stmt = parse_pdf_text(
        balance_only,
        "Checking - 2026-01.pdf",
        &[],
        Some("statement"),
    );
    assert_eq!(forced_stmt.document_kind, "statement");
}
