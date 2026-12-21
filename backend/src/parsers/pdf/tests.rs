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
Oak Ridge, TN 37831-6438                                                                      R M 01234567                          11/30/26
    EARNINGS                 HOURS    CURRENT           YEAR TO DATE            DEDUCTIONS              CURRENT            YEAR TO DATE
Reg. Pay                     173.33        8150.00            101650.00        FED Withholding               612.40              6736.40
Total gross                    0.00        8155.12            101706.32        FED Social Secu               505.62              5561.82
                                                                           FED Medicare Ta               118.25              1300.75
                                                                           PreTaxCCBasVisH               198.30              2181.30
                                                                           PreTx Delta Bas                20.15               221.65
                                                                           HealthSavings                 250.00              2750.00
                                                                           Pension Contrib               163.10              1794.10
                                                                           Roth Savings Pl               244.65              2691.15
                                                                           Net Pay                      6042.65             66469.15
STATEMENT OF EARNINGS AND DEDUCTIONS
";
    let doc = parse_pdf_text(text, "26.11 - November Paystub.pdf", &[], None);
    assert_eq!(doc.document_kind, "paystub");
    let ps = doc.paystub.expect("paystub");
    assert_eq!(ps.employer, "UT-Battelle (ORNL)");
    assert_eq!(ps.pay_date, "2026-11-25");
    assert_eq!(ps.period_start.as_deref(), Some("2026-11-01"));
    assert_eq!(ps.period_end.as_deref(), Some("2026-11-30"));
    assert_eq!(ps.gross_pay_cents, 815_512);
    assert_eq!(ps.net_pay_cents, 604_265);
    assert_eq!(ps.federal_tax_cents, 61_240);
    assert_eq!(ps.fica_tax_cents, 50_562);
    assert_eq!(ps.medicare_tax_cents, 11_825);
    assert_eq!(ps.health_insurance_cents, 21_845);
    assert_eq!(ps.hsa_cents, 25_000);
    assert_eq!(ps.retirement_401k_cents, 24_465);
    assert_eq!(ps.other_pretax_cents, 16_310);
}

#[test]
fn test_parse_uwcu_statement() {
    let text = "\
         Statement of Account
      Page: 1   Statement Date: 11/30/26
REWARDS CHECKING
555012345
             All Transactions by Date
                Date_Activity______________________________________________Amount______Balance
               10/31 Balance Forward -------------------------------------------->                          9,210.38
               11/02 ACH:METRO UTIL BOARD -CUB PAYMNT                       141.00-                          9,069.38
               11/21 Web Branch:UWCU VISA PAYMENT XX-7702                1,512.40-                          7,556.98
               11/23 ACH:UT-BATTELLE      -PAYROLL                       6,042.65                          13,599.63
               11/30 DIVIDEND PAID                                            .31                          13,599.94
DEPOSIT ACCOUNT SUMMARY
REWARDS CHECKING                  555012345       6,481.27              .100                  3.05
             uwcu.org
";
    let doc = parse_pdf_text(text, "Personal-Statement-2026-11-30.pdf", &[], None);
    assert_eq!(doc.detected_institution.as_deref(), Some("UW Credit Union"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("2345"));
    assert_eq!(doc.suggested_account_type.as_deref(), Some("checking"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(doc.ending_balance_cents, Some(648_127));
    assert_eq!(doc.transactions.len(), 4);
    assert_eq!(doc.transactions[0].amount_cents, -14_100);
    assert!(!doc.transactions[0].is_transfer);
    assert_eq!(doc.transactions[1].amount_cents, -151_240);
    assert!(doc.transactions[1].is_transfer);
    assert_eq!(doc.transactions[2].amount_cents, 604_265);
    assert_eq!(doc.transactions[3].amount_cents, 31);
}

#[test]
fn test_parse_uwcu_visa_credit_card_statement() {
    let nov_text = "\
      JANE DOE                                                                  Account Number: XXXX XXXX XXXX 4417
         ACCOUNT SUMMARY                                                        PAYMENT INFORMATION
        Credit Limit                                      $18,500.00            New Balance                    $3,617.09
        Statement Closing Date                     November 24, 2026            Payment Due Date       December 21, 2026
        Previous Balance                                   $1,512.40
        = New Balance                                      $3,617.09
         Or Visit: www.uwcu.org
       TRANSACTIONS
         Tran        Post
         Date        Date     Reference Number               Transaction Description                              Amount
        11/04       11/05      1234567N890ABCDEF             Sunrise Coffee   800-5550100 TN                        6.45
        11/19       11/19      7000001NK00AAAAAA             BALANCE TRANSFER          *                        2,500.00
        11/21       11/21      7000001NN00BB01CC             PAYMENT - THANK YOU                               -1,512.40
        11/23       11/24      7000002NPXXXXXX1Y             AMAZON MKTPLACE PMTS Amzn.com/bil CREDIT             -12.37
                                                             INTEREST CHARGED
        11/19       11/19                                    BALANCE TRANSFER FEE *INTEREST CHARGE*                75.00
        11/24       11/24                                    Interest Charge on Purchases                           0.00
        11/24       11/24                                    Interest Charge on Cash Advances                       0.00
      1234   KWH   001   PAGE 1 of 3   SIGA   O1AB1234
";
    let doc = parse_pdf_text(
        nov_text,
        "VisaSignatureRewardsCardAccountnumberendingin7702XXX7702-2026-11-24.pdf",
        &[],
        None,
    );
    assert_eq!(doc.document_kind, "statement");
    assert_eq!(doc.detected_institution.as_deref(), Some("UW Credit Union"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("4417"));
    assert_eq!(doc.suggested_account_name.as_deref(), Some("UWCU Visa Signature"));
    assert_eq!(doc.suggested_account_type.as_deref(), Some("credit_card"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-11-24"));
    assert_eq!(doc.ending_balance_cents, Some(361_709));
    assert_eq!(doc.transactions.len(), 5); // Two $0.00 interest rows skipped

    // Purchase -> negative expense with reference ID
    assert_eq!(doc.transactions[0].tx_date, "2026-11-04");
    assert_eq!(doc.transactions[0].post_date.as_deref(), Some("2026-11-05"));
    assert_eq!(doc.transactions[0].amount_cents, -645);
    assert_eq!(
        doc.transactions[0].external_tx_id.as_deref(),
        Some("1234567N890ABCDEF")
    );
    assert!(!doc.transactions[0].is_transfer);

    // Balance transfer principal -> negative transfer
    assert_eq!(doc.transactions[1].amount_cents, -250_000);
    assert!(doc.transactions[1].is_transfer);

    // Card payment -> positive transfer
    assert_eq!(doc.transactions[2].amount_cents, 151_240);
    assert!(doc.transactions[2].is_transfer);

    // Merchant refund -> positive non-transfer
    assert_eq!(doc.transactions[3].amount_cents, 1_237);
    assert!(!doc.transactions[3].is_transfer);

    // Balance transfer fee -> negative non-transfer expense
    assert_eq!(doc.transactions[4].amount_cents, -7_500);
    assert!(!doc.transactions[4].is_transfer);

    // January statement: December dates roll back to previous year (2025)
    let jan_text = "\
      JANE DOE                                                                  Account Number: XXXX XXXX XXXX 4417
        Credit Limit                                      $18,500.00            New Balance                      $198.44
        Statement Closing Date                      January 25, 2026            Payment Due Date       February 21, 2026
        = New Balance                                        $198.44
         Or Visit: www.uwcu.org
        12/27       12/28      7000003B12A3BCDE4             COFFEE ROASTERS MUNICH                                11.20
        01/10       01/12      2000004DN1XABCD0E             KROGER #812 SPRINGFIELD TN                            64.15
";
    let d_jan = parse_pdf_text(
        jan_text,
        "VisaSignatureRewardsCardAccountnumberendingin7702XXX7702-2026-01-25.pdf",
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
Account Ending 0-52004
Closing Date 01/23/26

Payment Summary
New Balance                                                 $1,182.56
Minimum Payment Due                                         $40.00

Account Summary
Pay In Full
Previous Balance                             $41.90
Equals New Balance                           $0.00

Account Total
Previous Balance                         $2,333.10
Equals New Balance                       $1,182.56

Visit www.americanexpress.com/pbc

Payments Details
*Indicates posting date
Date           Description                                                          Type              Amount
01/08/26*      AUTOPAY PAYMENT RECEIVED - THANK YOU                                                  -$1,618.27
01/20/26*      ELECTRONIC PAYMENT RECEIVED-THANK                                                     -$1,000.00

Credits Details
Date           Description                                                          Type              Amount
12/27/25*      AMEX Airline Fee Reimbursement                                       Pay Over Time      -$58.00
01/07/26       Platinum Hotel Credit                                                Pay Over Time     -$300.00

New Charges Details
Date       Description                                             Type            Foreign Spend     Amount
01/03/26   WIZZ AIR HUNGARY KFT BUDAPEST HU                        Pay Over Time         9,812.00     $27.64
01/07/26   LIDL 2146 STUTTGART DE                                  Pay Over Time            18,40     $21.57
01/19/26   GOOGLE *FI 12AB34 G.CO/HELPPAY# CA                      Pay Over Time                      $85.10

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
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("2004"));
    assert_eq!(
        doc.suggested_account_name.as_deref(),
        Some("American Express Platinum")
    );
    assert_eq!(doc.suggested_account_type.as_deref(), Some("credit_card"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-01-23"));
    assert_eq!(doc.ending_balance_cents, Some(118_256)); // NOT $0.00 from Pay In Full sub-bucket
    assert_eq!(doc.transactions.len(), 8);

    // Asterisk-dated payments captured & marked as transfers
    assert_eq!(doc.transactions[0].tx_date, "2026-01-08");
    assert_eq!(doc.transactions[0].amount_cents, 161_827);
    assert!(doc.transactions[0].is_transfer);

    assert_eq!(doc.transactions[1].tx_date, "2026-01-20");
    assert_eq!(doc.transactions[1].amount_cents, 100_000);
    assert!(doc.transactions[1].is_transfer);

    // Asterisk-dated credit captured, non-transfer, clean description without "Pay Over Time"
    assert_eq!(doc.transactions[2].tx_date, "2025-12-27");
    assert_eq!(doc.transactions[2].amount_cents, 5_800);
    assert!(!doc.transactions[2].is_transfer);
    assert_eq!(doc.transactions[2].raw_description, "AMEX Airline Fee Reimbursement");

    assert_eq!(doc.transactions[3].amount_cents, 30_000);
    assert_eq!(doc.transactions[3].raw_description, "Platinum Hotel Credit");

    // Foreign spend (HUF 9,812.00 -> $27.64 USD, EUR 18,40 -> $21.57 USD) uses USD, not foreign currency!
    assert_eq!(doc.transactions[4].amount_cents, -2_764);
    assert_eq!(
        doc.transactions[4].raw_description,
        "WIZZ AIR HUNGARY KFT BUDAPEST HU"
    );
    assert_eq!(doc.transactions[5].amount_cents, -2_157);
    assert_eq!(doc.transactions[5].raw_description, "LIDL 2146 STUTTGART DE");
    assert_eq!(doc.transactions[6].amount_cents, -8_510);
    assert_eq!(
        doc.transactions[6].raw_description,
        "GOOGLE *FI 12AB34 G.CO/HELPPAY# CA"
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
Account number: XXXXXXX9001
Account: M1 Cash Account
Closing balance                                      $8,412.90
M1: The Finance Super App®
Activity
Date          Description                         Amount    Date         Description                          Amount
2026-11-02    Instant transfer from M1 Borrow   $2,000.00   2026-11-30   Interest application                  $22.84
Terms and conditions
";
    let d_hysa = parse_pdf_text(hysa, "M1 HYSA.pdf", &[], None);
    assert_eq!(d_hysa.detected_institution.as_deref(), Some("M1 Finance"));
    assert_eq!(d_hysa.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(d_hysa.ending_balance_cents, Some(841_290));
    assert_eq!(d_hysa.transactions.len(), 2);
    assert_eq!(d_hysa.transactions[0].amount_cents, 200_000);
    assert!(d_hysa.transactions[0].is_transfer);
    assert_eq!(d_hysa.transactions[1].amount_cents, 2_284);

    let schwab = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $12,731.44
Schwab Retirement Plan Services, Inc.
";
    let d_schwab = parse_pdf_text(schwab, "Schwab 401k.pdf", &[], None);
    assert_eq!(d_schwab.document_kind, "balance_statement");
    assert_eq!(d_schwab.detected_institution.as_deref(), Some("Charles Schwab"));
    assert_eq!(d_schwab.statement_date.as_deref(), Some("2026-09-30"));
    assert_eq!(d_schwab.ending_balance_cents, Some(1_273_144));

    let apex = "\
APEX CLEARING CORPORATION
November 1, 2026 - November 30, 2026
ACCOUNT NUMBER                 5ZZ-12345-10 RR NMA
APEX C/F ROTH IRA
M1 FINANCE
Total Equity Holdings                           $61,204.18                       $59,873.40
";
    let d_apex = parse_pdf_text(apex, "M1 Roth.pdf", &[], None);
    assert_eq!(d_apex.document_kind, "balance_statement");
    assert_eq!(d_apex.detected_institution.as_deref(), Some("M1 Finance"));
    assert_eq!(d_apex.statement_date.as_deref(), Some("2026-11-30"));
    assert_eq!(d_apex.ending_balance_cents, Some(5_987_340));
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
fn test_credit_card_single_list_credits_and_header_like_descriptions() {
    // Single transaction list with no "Payments and Credits" header: signed
    // amounts are credits, and descriptions containing header keywords
    // ("Purchases", "Debits") must still be parsed as transactions.
    let text = r#"
JPMORGAN CHASE BANK
Account Number: XXXX-XXXX-XXXX-4821
Statement Closing Date: 11/25/2026
New Balance: $1,342.18
Credit Limit: $15,000.00

ACCOUNT ACTIVITY
11/05   PAYMENT THANK YOU - WEB                                  -1,100.00
11/07   TRADER JOE'S #412                                            88.42
11/09   AMAZON MKTPLACE RETURN                                     (25.99)
11/10   STATEMENT CREDIT                                            10.00 CR
11/24   INTEREST CHARGE ON PURCHASES                                12.34
11/26   POS DEBITS ADJUSTMENT                                        9.99
"#;
    let doc = parse_pdf_text(text, "chase_nov.pdf", &[], None);
    let amounts: Vec<i64> = doc.transactions.iter().map(|t| t.amount_cents).collect();
    assert_eq!(amounts, vec![110_000, -8_842, 2_599, 1_000, -1_234, -999]);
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
Loan Number: 1000045678
Payment Due Date: January 1, 2027
Amount Due: $2,183.42
Explanation of Amount Due
Contractual Amount Due
Principal: $402.18
Interest: $1,512.66
Escrow (Taxes and Insurance): $268.58
Regular Monthly Payment: $2,183.42
Unpaid Principal Balance: $303,047.55
Escrow Balance: $1,288.40
Interest Rate: 6.125%
Past Payments Breakdown          As of Last Stmt          Paid Year to Date
Principal:                              $400.11                 $4,671.02
Interest:                            $1,514.73                 $18,290.44
Escrow (Taxes & Insurance):             $268.58                 $3,222.96
";
    let doc = parse_pdf_text(text, "Mortgage Statement - December 2026.pdf", &[], None);
    assert_eq!(doc.document_kind, "mortgage");
    assert_eq!(doc.detected_institution.as_deref(), Some("PennyMac"));
    assert_eq!(doc.detected_account_last_four.as_deref(), Some("5678"));
    assert_eq!(doc.statement_date.as_deref(), Some("2026-12-06"));
    assert_eq!(doc.ending_balance_cents, Some(30_304_755));
    let m = doc.mortgage.expect("mortgage parsed");
    assert_eq!(m.unpaid_principal_cents, 30_304_755);
    assert_eq!(m.escrow_balance_cents, 128_840);
    assert_eq!(m.interest_rate_millipct, 6125);
    assert_eq!(m.payment_due_cents, 218_342);
    assert_eq!(m.principal_due_cents, 40_218);
    assert_eq!(m.interest_due_cents, 151_266);
    assert_eq!(m.escrow_due_cents, 26_858);
    assert_eq!(m.ytd_principal_cents, 467_102);
    assert_eq!(m.ytd_interest_cents, 1_829_044);
    assert_eq!(m.ytd_escrow_cents, 322_296);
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
                                   92418.36                                                   6811.25                                               92418.36                                               6811.25
3 Social security wages                               4 Social security tax withheld                             3 Social security wages                               4 Social security tax withheld
                                   92418.36                                                   5729.94                                               92418.36                                               5729.94
5 Medicare wages and tips                             6 Medicare tax withheld                                    5 Medicare wages and tips                             6 Medicare tax withheld
                                   92418.36                                                   1340.07                                               92418.36                                               1340.07
c Employer's name, address, and ZIP code                                                                         c Employer's name, address, and ZIP code

            UT-Battelle, LLC                                                                                                 UT-Battelle, LLC
11 Nonqualified plans                                 12a See instructions for box 12                            11 Nonqualified plans                                 12a See instructions for box 12
                                                           DD                                16204.80                                                                     DD                              16204.80
                                                          W                                    5200.00                                                                    W                                5200.00
                                                          AA                                   2810.40                                                                    AA                               2810.40
e Employee's first name and initial       Last name                                        Suff.
            JANE D DOE
16 State wages, tips, etc.                            19 Local income tax
17 State income tax                                   20 Locality name
W-2 Wage and Tax Statement 2025
";
    let d_4up = parse_pdf_text(w2_4up, "W2 Employer - 2025.pdf", &[], None);
    assert_eq!(d_4up.document_kind, "w2");
    let w2_4 = d_4up.w2.expect("4up w2 parsed");
    assert_eq!(w2_4.tax_year, 2025);
    assert_eq!(w2_4.employer, "UT-Battelle, LLC");
    assert_eq!(w2_4.employee_name, "JANE D DOE");
    assert_eq!(w2_4.box1_wages_cents, 9_241_836);
    assert_eq!(w2_4.box2_fed_tax_cents, 681_125);
    assert_eq!(w2_4.box3_ss_wages_cents, 9_241_836);
    assert_eq!(w2_4.box4_ss_tax_cents, 572_994);
    assert_eq!(w2_4.box5_medicare_wages_cents, 9_241_836);
    assert_eq!(w2_4.box6_medicare_tax_cents, 134_007);
    assert_eq!(w2_4.box12_health_cents, 1_620_480);
    assert_eq!(w2_4.box12_hsa_cents, 520_000);
    assert_eq!(w2_4.box12_401k_roth_cents, 281_040);
    assert_eq!(w2_4.box12_401k_trad_cents, 0);
    assert_eq!(w2_4.box16_state_wages_cents, 0);
    assert_eq!(w2_4.box17_state_tax_cents, 0);

    let f1040_text = "\
Form 1040 U.S. Individual Income Tax Return 2025
[X] Married filing jointly
9  Add lines 1z through 8. This is your total income      136,900
11 Subtract line 10 from line 9. This is your adjusted gross income  132,750
12 Standard deduction or itemized deductions               30,000
15 Subtract line 14 from line 11. This is your taxable income        102,750
24 Add lines 22 and 23. This is your total tax             12,980
33 Add lines 25d, 26, and 32. These are your total payments          14,210
34 If line 33 is more than line 24, amount you overpaid     1,230
";
    let d_1040 = parse_pdf_text(f1040_text, "2025 Tax Return.pdf", &[], None);
    assert_eq!(d_1040.document_kind, "tax_return");
    let tr = d_1040.tax_return.expect("1040 parsed");
    assert_eq!(tr.tax_year, 2025);
    assert_eq!(tr.filing_status, "married_filing_jointly");
    assert_eq!(tr.total_income_cents, 13_690_000);
    assert_eq!(tr.agi_cents, 13_275_000);
    assert_eq!(tr.taxable_income_cents, 10_275_000);
    assert_eq!(tr.total_tax_cents, 1_298_000);
    assert_eq!(tr.refund_cents, 123_000);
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
   9   Add lines 1z, 2b, 3b, 4b, 5b, 6b, 7, and 8. This is your total income . . . . . . .    9      141,800.
  11   Subtract line 10 from line 9. This is your adjusted gross income . . . . . . . . .    11      141,800.
  12   Standard deduction or itemized deductions (from Schedule A) . . . . . . . . . . . .   12       29,200.
  15   Subtract line 14 from line 11. If zero or less, enter -0-. This is your taxable income . 15   112,600.
 For Disclosure, Privacy Act, and Paperwork Reduction Act Notice, see separate instructions. Form 1040 (2024)
 Form 1040 (2024)   JANE DOE & JOHN DOE                                                        Page 2
  24   Add lines 22 and 23. This is your total tax . . . . . . . . . . . . . . . . . . . .   24       15,920.
  33   Add lines 25d, 26, and 32. These are your total payments . . . . . . . . . . . . . .  33       14,375.
 Refund   34   If line 33 is more than line 24, subtract line 24 from line 33. This is the amount you overpaid . . 34
      35a  Amount of line 34 you want refunded to you. If Form 8888 is attached, check here . . . 35a
 Amount   37   Subtract line 33 from line 24. This is the amount you owe.
 You Owe       For details on how to pay, go to www.irs.gov/Payments or see instructions . . . . 37     1,545.
 Go to www.irs.gov/Form1040 for instructions and the latest information. Form 1040 (2024)
 Form 8889
 Attach to Form 1040, 1040-SR, or 1040-NR.
   9   Employer contributions made to your HSAs for 2024 . . . . . . . . 9   4,200.
  11   Add lines 9 and 10 . . . . . . . . . . . . . . . . . . . . . . . 11   4,200.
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
    assert_eq!(tr24.total_income_cents, 14_180_000);
    assert_eq!(tr24.agi_cents, 14_180_000);
    assert_eq!(tr24.deduction_cents, 2_920_000);
    assert_eq!(tr24.taxable_income_cents, 11_260_000);
    assert_eq!(tr24.total_tax_cents, 1_592_000);
    assert_eq!(tr24.total_payments_cents, 1_437_500);
    assert_eq!(tr24.refund_cents, 0);
    assert_eq!(tr24.amount_owed_cents, 154_500);

    // 2025 IRS Form 1040 layout: Line 11a/11b AGI, Line 12e Standard Deduction, Refund on 34/35a,
    // 0. on wrapped Line 37, plus attached Schedule 3 noise.
    let irs_2025 = "\
   1040 U.S. Individual Income Tax Return 2025
 Filing Status               Single                                            Head of household (HOH)
                       X Married filing jointly (even if only one had income)   Qualifying surviving spouse (QSS)
   9   Add lines 1z, 2b, 3b, 4b, 5b, 6b, 7a, and 8. This is your total income . . . . . . .   9      113,700.
  11a  Subtract line 10 from line 9. This is your adjusted gross income . . . . . . . . . .  11a     113,700.
 Form 1040 (2025)   JANE DOE & JOHN DOE                                                        Page 2
  11b  Amount from line 11a (adjusted gross income) . . . . . . . . . . . . . . . . . . . .  11b 113,700.
   e   Standard deduction or itemized deductions (from Schedule A) . . . . . . . . . . . .   12e      31,500.
  15   Subtract line 14 from line 11b. If zero or less, enter -0-. This is your taxable income . 15   82,200.
  24   Add lines 22 and 23. This is your total tax . . . . . . . . . . . . . . . . . . . .   24        7,460.
  33   Add lines 25d, 26, and 32. These are your total payments . . . . . . . . . . . . . .  33        9,105.
 Refund   34   If line 33 is more than line 24, subtract line 24 from line 33. This is the amount you overpaid . . 34   1,645.
      35a  Amount of line 34 you want refunded to you. If Form 8888 is attached, check here . . . 35a  1,645.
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
    assert_eq!(tr25.total_income_cents, 11_370_000);
    assert_eq!(tr25.agi_cents, 11_370_000);
    assert_eq!(tr25.deduction_cents, 3_150_000);
    assert_eq!(tr25.taxable_income_cents, 8_220_000);
    assert_eq!(tr25.total_tax_cents, 746_000);
    assert_eq!(tr25.total_payments_cents, 910_500);
    assert_eq!(tr25.refund_cents, 164_500);
    assert_eq!(tr25.amount_owed_cents, 0);
}

#[test]
fn test_parse_investment_statements_holdings_and_performance() {
    // 1. M1 Individual Brokerage with margin cash, dividends, transfer out, and holdings + instrument names
    let m1_brok = "\
Statement period: 11/01/2026 to 11/30/2026
Account number: XXXX8002
Account: M1 Individual Brokerage Account
Description                      Last period      Current period              Change
Cash                              $(742.15)          $(2,731.60)          $(1,989.45)
Equities                        $10,206.47           $9,978.12              $(228.35)
Total portfolio                  $9,464.32           $7,246.52           $(2,217.80)
  Paid dividends                                          $3.91             $142.66
  Substitute payments                                     $3.58               $31.20
  Fully paid lending proceeds                             $0.04                $0.29
  Margin interest                                        $(0.64)              $(0.64)
   VANGUARD SPECIALIZ…        P/L $331.40        VANGUARD TAX-MANAG…       P/L $208.77      Securities purchased                                    $0.00           $(1,024.18)
  Transfer out                                       $(2,000.00)          $(2,000.00)
M1: The Finance Super App®
\x0c
Total portfolio
 Symbol                           Quantity     Price   Market value   Cost basis           Unrealized P/L
 VOO                               6.20418   $672.84     $4,174.42    $2,951.30               $1,223.12
 VEA                              11.25000    $67.03       $754.09      $545.32                 $208.77
 VNQ                               1.27104    $95.15       $120.94      $114.80                    $6.14
 BNDX                              0.31455    $47.73        $15.01       $16.69                  $(1.68)
 Total                                                  $5,064.46     $3,628.11               $1,436.35

Positions held
 Symbol                           Quantity     Price   Market value
 VOO                               6.20418   $672.84     $4,174.42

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
    assert_eq!(inv.beginning_balance_cents, 946_432);
    assert_eq!(inv.ending_balance_cents, 724_652);
    assert_eq!(inv.cash_balance_cents, -273_160);
    assert_eq!(inv.securities_value_cents, 997_812);
    assert_eq!(inv.dividends_cents, 753); // 3.91 + 3.58 + 0.04
    assert_eq!(inv.ytd_dividends_cents, 17_415); // 142.66 + 31.20 + 0.29
    assert_eq!(inv.fees_cents, 64);
    assert_eq!(inv.net_transfers_cents, -200_000);
    assert_eq!(inv.gain_loss_cents, -21_780); // 7246.52 - 9464.32 - (-2000.00)
    assert_eq!(inv.holdings.len(), 4);
    assert_eq!(inv.holdings[0].symbol, "VOO");
    assert_eq!(inv.holdings[0].name, "VANGUARD INDEX FDS S&P 500 ETF SHS");
    assert_eq!(inv.holdings[0].asset_class, "us_equity");
    assert_eq!(inv.holdings[0].market_value_cents, 417_442);
    assert_eq!(inv.holdings[0].cost_basis_cents, Some(295_130));
    assert_eq!(inv.holdings[0].unrealized_gain_cents, Some(122_312));
    assert_eq!(inv.holdings[1].asset_class, "intl_equity");
    assert_eq!(inv.holdings[2].asset_class, "real_estate");
    assert_eq!(inv.holdings[3].asset_class, "fixed_income");
    assert_eq!(inv.holdings[3].unrealized_gain_cents, Some(-168));

    // 2. Apex Clearing / M1 Roth IRA with C + O merged shares, vertical margin watermark, and IRS Page 12
    let apex_ira = "\
APEX CLEARING CORPORATION
November 1, 2026 - November 30, 2026
ACCOUNT NUMBER                 5ZZ-12345-10 RR NMA
APEX C/F ROTH IRA
M1 FINANCE
    Cash account                                              $5.12                         $21.47
    Securities                                         61,199.06                       59,851.93
    Total Equity Holdings                           $61,204.18                       $59,873.40
    Dividends                                               $15.88                        $702.15
    Substitute payments                                       $3.20                         $44.95
\x0c
    E QU I T I E S / OPT I O N S
    INVESCO DB COMMODITY INDEX            DBC       C                    8.10000   $29.37    $237.90       $271.85         -12%                   .397%
      TRACKING FD UNIT
    VANGUARD INTERMEDIATE TERM            BIV       C                    0.35000    74.22      25.98          26.03         <-1            1       .044
      BOND ETF
      Estimated Yield = 3.07%
I   VANGUARD S&P 500 ETF                  VOO       C                   12.38490   672.84    8,333.06     8,601.25           -3           92     13.913
      Estimated Yield = 1.10%
    VANGUARD INTERMEDIATE TERM            BIV       O                    3          74.22     222.66         223.17         <-1           10       .303
      BOND ETF
      Estimated Yield = 4.49%
    Total Equities                                                                         $8,819.60                                    $103     14.657%
\x0c
    CONTRIBUTION 2026                                                 1,750.00
    FAIR MARKET VALUE - 12/31/25                                     53,418.27
";
    let d_apex = parse_pdf_text(apex_ira, "M1 Roth IRA - Nov 2026.pdf", &[], None);
    let ainv = d_apex.investment_statement.expect("Apex investment statement");
    assert_eq!(ainv.beginning_balance_cents, 6_120_418);
    assert_eq!(ainv.ending_balance_cents, 5_987_340);
    assert_eq!(ainv.cash_balance_cents, 2_147);
    assert_eq!(ainv.dividends_cents, 1_908);
    assert_eq!(ainv.ytd_dividends_cents, 74_710);
    assert_eq!(ainv.ytd_employee_contributions_cents, 175_000);
    assert_eq!(ainv.prior_year_end_value_cents, Some(5_341_827));
    assert_eq!(ainv.gain_loss_cents, -133_078);
    assert_eq!(ainv.ytd_gain_loss_cents, 5_987_340 - 5_341_827 - 175_000);
    // DBC, BIV (merged C+O!), VOO -> 3 unique holdings
    assert_eq!(ainv.holdings.len(), 3);
    assert_eq!(ainv.holdings[0].symbol, "DBC");
    assert_eq!(ainv.holdings[0].asset_class, "commodities");
    assert_eq!(ainv.holdings[1].symbol, "BIV");
    assert_eq!(ainv.holdings[1].asset_class, "fixed_income");
    assert_eq!(ainv.holdings[1].market_value_cents, 2_598 + 22_266);
    assert_eq!(ainv.holdings[1].est_annual_income_cents, Some(1_100));
    assert_eq!(ainv.holdings[2].symbol, "VOO");
    assert_eq!(ainv.holdings[2].est_annual_income_cents, Some(9_200));
    assert_eq!(ainv.holdings[2].yield_bps, Some(110));

    // 3. Charles Schwab Workplace 401(k) Statement with employer match, vested balance & funds
    let schwab_401k = "\
YOUR SAVINGS PLAN FOR EMPLOYEES AT ORNL STATEMENT
Period covered: JULY 1, 2026 TO SEPTEMBER 30, 2026
Your Account Value                                        $12,731.44
Change in Plan Account Value
                                                 This Period               This Year
Beginning Value                                 $11,540.27                $8,312.05
Your Contributions                                  715.38                 2,146.14
Employer Contributions                                357.69                1,073.07
Individual Transaction Fees*                             0.00                    0.00
Plan Administration and Other                          (6.50)                 (22.50)
Gain/Loss/Net Income                                124.60                1,222.68
Ending Value                                    $12,731.44              $12,731.44
Vested Amount                                    $8,540.19
Schwab Retirement Plan Services, Inc.
\x0c
Asset Allocation and Account Value
STOCKS & STOCK FUNDS                            95%
Large Company                                   75%
ORNL Equity Index Non-Lendable Unit                           736.9000        $13.08               $9,638.65
International / Global                          10%
ORNL MSCI ACWI ex-U.S. Index Non-Le                           100.4200        $13.14                $1,319.52
BONDS & BOND FUNDS                                2%
ORNL U.S. Debt Index Non-Lendable U                             20.5500       $10.15                  $208.58
CAPITAL PRESERVATION FUNDS                        3%
Invesco Stable Value Fund                                     521.5633          $3.00               $1,564.69
TOTAL ACCOUNT VALUE                            100%                                               $12,731.44
";
    let d_schwab = parse_pdf_text(schwab_401k, "Schwab 401k - Sep 2026.pdf", &[], None);
    let sinv = d_schwab.investment_statement.expect("Schwab 401k statement");
    assert_eq!(sinv.period_start.as_deref(), Some("2026-07-01"));
    assert_eq!(sinv.statement_date, "2026-09-30");
    assert_eq!(sinv.beginning_balance_cents, 1_154_027);
    assert_eq!(sinv.prior_year_end_value_cents, Some(831_205));
    assert_eq!(sinv.employee_contributions_cents, 71_538);
    assert_eq!(sinv.ytd_employee_contributions_cents, 214_614);
    assert_eq!(sinv.employer_contributions_cents, 35_769);
    assert_eq!(sinv.ytd_employer_contributions_cents, 107_307);
    assert_eq!(sinv.fees_cents, 650);
    assert_eq!(sinv.gain_loss_cents, 12_460);
    assert_eq!(sinv.ytd_gain_loss_cents, 122_268);
    assert_eq!(sinv.ending_balance_cents, 1_273_144);
    assert_eq!(sinv.vested_balance_cents, Some(854_019));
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
        "Jane M1 Investment - 2026-01.pdf",
        &[],
        Some("balance_statement"),
    );
    assert_eq!(forced_bal.document_kind, "balance_statement");
    assert!(forced_bal.transactions.is_empty());

    // 2. Auto-detecting with filename hints on an Investment filename with 0 transactions also selects balance_statement
    let mut auto_bal = parse_pdf_text(
        garbled_m1,
        "Jane M1 Investment - 2026-01.pdf",
        &[],
        None,
    );
    let hints = parse_filename_hints("Jane M1 Investment - 2026-01.pdf");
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

#[test]
fn test_detect_year_is_deterministic_and_ignores_future_notices() {
    // One mention of each year: the old HashMap tie-break picked either at random.
    let text = "December 2026\nWe are making changes effective 02/01/2027.\n";
    assert_eq!(detect_year_from_text_as_of(text, 2026), Some(2026));
    // Ties among past years go to the later year.
    assert_eq!(detect_year_from_text_as_of("2024 summary\n2025 statement\n", 2026), Some(2025));
    // A document that only mentions a future year still gets one.
    assert_eq!(detect_year_from_text_as_of("Tax year 2030\n", 2026), Some(2030));
}

#[test]
fn test_resolve_statement_row_date_anchors_to_closing_date() {
    let close = chrono::NaiveDate::from_ymd_opt(2026, 1, 25);
    // December rows on a January statement belong to the prior year.
    assert_eq!(resolve_statement_row_date("12/27", close, Some(2027)).as_deref(), Some("2025-12-27"));
    assert_eq!(resolve_statement_row_date("Dec 27", close, Some(2027)).as_deref(), Some("2025-12-27"));
    assert_eq!(resolve_statement_row_date("01/03", close, Some(2027)).as_deref(), Some("2026-01-03"));
    // Explicit years are kept as written.
    assert_eq!(resolve_statement_row_date("12/27/24", close, None).as_deref(), Some("2024-12-27"));
    // Feb 29 resolves to the nearest leap year on or before closing.
    let close_2029 = chrono::NaiveDate::from_ymd_opt(2029, 1, 10);
    assert_eq!(resolve_statement_row_date("02/29", close_2029, None).as_deref(), Some("2028-02-29"));
    // No closing date: fall back to the detected year.
    assert_eq!(resolve_statement_row_date("11/05", None, Some(2026)).as_deref(), Some("2026-11-05"));
}

#[test]
fn test_generic_statement_rows_take_year_from_closing_date() {
    // Mirrors a real Chase layout: the only 4-digit years in the head are the statement
    // month and a future terms-change notice. Rows were previously dated 2027.
    let text = r#"
                            December 2026                         ULTIMATE REWARDS
    New Balance                                                            $1,986.30
    Opening/Closing Date                                 10/29/26 - 11/28/26
    Credit Access Line                                                    $20,000
    We are making the following changes to your account, effective 02/01/2027.

 ACCOUNT ACTIVITY
 PAYMENTS AND OTHER CREDITS
  10/29                    COSTCO WHSE #2232 SHELBYVILLE TN                  -4.37
 PURCHASE
  10/27                    CHICK-FIL-A #01234 RIVERTON TN                    23.60
  11/16                    CHICK-FIL-A #04321 CENTER CITY TN                 24.73
"#;
    let doc = parse_statement_text(text, "Chase-Statement-2026-11-28.pdf");
    assert_eq!(doc.statement_date.as_deref(), Some("2026-11-28"));
    let dates: Vec<&str> = doc.transactions.iter().map(|t| t.tx_date.as_str()).collect();
    assert_eq!(dates, vec!["2026-10-29", "2026-10-27", "2026-11-16"]);
}

const ALLY_STATEMENT: &str = "\
                       Ally Bank                                                    Statement Date
                       P.O. Box 70377                                                    04/13/2026
                  Account Name             Account Number          Beginning Balance              Ending Balance
                  Savings Account            xxxxxx1234                 $5,000.00                    $3,512.50
               Ally Bank Member FDIC                                                    STMTCMB100 05/2013
\u{0c}
                 Account Number: xxxxxx1234                    Open Date: 01/02/2020
                 Product: Savings Account                      Account Ownership: Single
                 Summary
                 Beginning Balance, as of 03/14/2026   $5,000.00   Days In Statement Period         31
                 Ending Balance, as of 04/13/2026      $3,512.50

                 Activity
                 Date           Description                         Credits              Debits                Balance
                 03/14/2026     Beginning Balance                                                            $5,000.00
                 03/20/2026     NOW Withdrawal                         $0.00          -$1,000.00             $4,000.00
                                Requested transfer to Pat Example
                                (FIRST TEST BANK Checking
                                XXXXXX9999)
                 03/25/2026     ACH Withdrawal                         $0.00            -$500.00             $3,500.00
                                Brokerage Cash Deposit
                                 Deposit
                 04/13/2026     Interest Paid                         $12.50              -$0.00             $3,512.50
                 04/13/2026     Ending Balance                                                               $3,512.50

               Ally Bank Member FDIC                                                    STMTCMB100 05/2013
";

#[test]
fn test_parse_ally_statement_activity_adds_up() {
    let d = parse_pdf_text(ALLY_STATEMENT, "Ally Savings - 2026-04.pdf", &[], None);
    assert_eq!(d.parser_used, "Ally Bank Statement Parser");
    assert_eq!(d.document_kind, "statement");
    assert_eq!(d.detected_institution.as_deref(), Some("Ally Bank"));
    assert_eq!(d.detected_account_last_four.as_deref(), Some("1234"));
    assert_eq!(d.suggested_account_type.as_deref(), Some("savings"));
    assert_eq!(d.statement_date.as_deref(), Some("2026-04-13"));
    assert_eq!(d.ending_balance_cents, Some(351_250));
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);

    let t = &d.transactions;
    assert_eq!(t.len(), 3);
    assert_eq!((t[0].tx_date.as_str(), t[0].amount_cents), ("2026-03-20", -100_000));
    assert!(t[0].is_transfer);
    assert_eq!(
        t[0].raw_description,
        "NOW Withdrawal Requested transfer to Pat Example (FIRST TEST BANK Checking XXXXXX9999)"
    );
    assert_eq!(t[0].merchant, "Requested transfer to Pat Example");
    assert_eq!(t[1].amount_cents, -50_000);
    assert_eq!(t[1].merchant, "Brokerage Cash Deposit");
    assert!(t[1].is_transfer);
    assert_eq!(t[2].amount_cents, 1_250);
    assert!(!t[2].is_transfer, "interest is income, not a transfer");

    // An Ally statement is never mistaken for one that merely lists Ally transfers.
    let other_bank = "Checking statement\nACH:ALLY BANK -P2P   100.00\n";
    assert_ne!(
        parse_pdf_text(other_bank, "x.pdf", &[], None).parser_used,
        "Ally Bank Statement Parser"
    );
}

#[test]
fn test_parse_ally_statement_warns_when_rows_are_missing() {
    // Drop the interest row: the running balance and the total no longer add up.
    let text: String = ALLY_STATEMENT
        .lines()
        .filter(|l| !l.contains("Interest Paid"))
        .collect::<Vec<_>>()
        .join("\n");
    let d = parse_pdf_text(&text, "Ally Savings - 2026-04.pdf", &[], None);
    assert_eq!(d.transactions.len(), 2);
    assert_eq!(d.warnings.len(), 1, "{:?}", d.warnings);
    let w = &d.warnings[0];
    assert!(w.contains("does not add up"), "{w}");
    assert!(w.contains("is $3,500.00") && w.contains("ends at $3,512.50"), "{w}");
}

const M1_BROKERAGE: &str = "\
                                                                         Statement period: 11/01/2026 to 11/30/2026
                                                                                  Account number: XXXX5555
                                                                         Account: M1 Individual Brokerage Account
                         Description                      Last period      Current period              Change
                         Cash                                 $100.00           $(1,894.50)          $(1,994.50)
                         Equities                           $9,900.00           $9,800.00              $(100.00)
                         Total portfolio                   $10,000.00           $7,905.50           $(2,094.50)
                         Activity summary
                         Opening balance                                     $100.00
                           Transfer out                                  $(2,000.00)          $(2,000.00)
                         Closing balance                                 $(1,894.50)
M1: The Finance Super App®
\u{0c}
 Activity
 Record date        Activity date    Transaction       Description              Symbol Side   Quantity    Price      Comm    Fees           Net
 11/02/2026         11/02/2026       Cash movement     Internal cash transfer   --      --         --      --         --      --     $(2,000.00)
 11/04/2026         11/04/2026       Dividend          DIV:VTI(0.9000/sh):TAXCD:A VTI   --         --      --         --      --          $4.50
 11/05/2026         11/05/2026       Cash movement     ACH deposit              --      --         --      --         --      --        $250.00
 11/06/2026         11/06/2026       Trade             Buy VTI                  VTI     Buy     0.8       $300.00    $0.00   $0.00   $(249.00)
";

#[test]
fn test_parse_m1_brokerage_cash_movements_and_add_up_check() {
    let d = parse_pdf_text(M1_BROKERAGE, "M1 Brokerage.pdf", &[], None);
    assert_eq!(d.parser_used, "M1 Finance Brokerage Statement Parser");
    assert_eq!(d.document_kind, "balance_statement");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    // Only money entering or leaving the account; dividends and trades stay inside.
    let t = &d.transactions;
    assert_eq!(t.len(), 2);
    assert_eq!((t[0].tx_date.as_str(), t[0].amount_cents), ("2026-11-02", -200_000));
    assert_eq!(t[0].raw_description, "Cash movement: Internal cash transfer");
    assert!(t[0].is_transfer);
    assert_eq!(t[1].amount_cents, 25_000);
    assert!(t[1].is_transfer);
    assert_ne!(t[0].dedup_hash, t[1].dedup_hash);

    let missing_row: String = M1_BROKERAGE
        .lines()
        .filter(|l| !l.contains("Buy VTI"))
        .collect::<Vec<_>>()
        .join("\n");
    let d = parse_pdf_text(&missing_row, "M1 Brokerage.pdf", &[], None);
    assert_eq!(d.warnings.len(), 1, "{:?}", d.warnings);
    assert!(d.warnings[0].contains("does not add up"), "{:?}", d.warnings);
}

const APEX_IRA: &str = "\
APEX CLEARING CORPORATION
April 1, 2026 - April 30, 2026
ACCOUNT NUMBER                 9XX-11111-10 RR NMA
APEX C/F ROTH IRA
M1 FINANCE
Total Equity Holdings                           $50,000.00                       $51,000.00
     F U N DS P A I D A ND RE C EI V E D
     CN6             04/02/26       C        CONTRIBUTION 2026                         100
                                               SEN(20260402000001)
     JOURNAL         04/06/26       O        XFER CASH FROM FFS                                          11.69
     DIVIDEND        04/06/26       C        VANGUARD INDEX FUNDS                                                    0.40
\u{0c}     April 1, 2026 - April 30, 2026
T
     ACCOUNT NUMBER         9XX-11111-10 RR NMA
R    F U N DS P A I D A ND RE C EI V E D (continued)
I    CN6             04/16/26       C        CONTRIBUTION 2026                            100
                                               SEN(20260416000002)
     JOURNAL         01/16/26       C        FAIR MARKET VALUE - 12/31/25            48,000.00
     CN6             04/02/26       C        ACH DEPOSIT                                                             100.00
                                               SEN(20260402000001)
     JOURNAL         04/06/26       C        XFER FFS TO CASH                                                         11.69
     CN6             04/16/26       C        ACH DEPOSIT                                                             100.00
                                               SEN(20260416000002)
     Total Funds Paid And Received                                                                        $11.69    $212.09

     S EC U R I T I ES RE C EI V E D A N D D EL I V ER ED
";

#[test]
fn test_parse_apex_ach_deposits_with_add_up_check() {
    let d = parse_pdf_text(APEX_IRA, "M1 Roth.pdf", &[], None);
    assert_eq!(d.parser_used, "Apex Clearing / M1 IRA Statement Parser");
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    let t = &d.transactions;
    assert_eq!(t.len(), 2);
    assert_eq!((t[0].tx_date.as_str(), t[0].amount_cents), ("2026-04-02", 10_000));
    assert_eq!(t[0].external_tx_id.as_deref(), Some("apex-sen:20260402000001"));
    assert_eq!(t[1].external_tx_id.as_deref(), Some("apex-sen:20260416000002"));
    assert!(t.iter().all(|t| t.is_transfer));

    // A deposit missing from the section breaks both checks.
    let missing: String = APEX_IRA
        .lines()
        .filter(|l| !l.contains("04/16/26       C        ACH DEPOSIT"))
        .collect::<Vec<_>>()
        .join("\n");
    let d = parse_pdf_text(&missing, "M1 Roth.pdf", &[], None);
    assert_eq!(d.transactions.len(), 1);
    assert!(d.warnings.iter().any(|w| w.contains("2 contribution memo line(s) but 1 deposit(s)")), "{:?}", d.warnings);
    assert!(d.warnings.iter().any(|w| w.contains("does not add up")), "{:?}", d.warnings);
}
