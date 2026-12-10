//! AAPI category labels. If APPIC revises the AAPI, this is the one file to update.

use serde::{Deserialize, Serialize};

pub const DEGREES: [&str; 2] = ["Doctoral", "Terminal Masters"];

pub const SETTING_TYPES: [&str; 14] = [
    "Child Guidance Clinic",
    "Community Mental Health Center",
    "Department Clinic",
    "Forensic/Justice Setting (e.g., jail, prison)",
    "Inpatient Psychiatric Hospital",
    "Medical Clinic/Hospital",
    "Outpatient Psychiatric Clinic/Hospital",
    "Partial Hospitalization/Intensive Outpatient Programs",
    "Private Practice",
    "Residential/Group Home",
    "School",
    "University Counseling Center/Student Mental Health Center",
    "VA Medical Center",
    "Other",
];

pub const RACES: [&str; 7] = [
    "African American/Black/African Origin",
    "Asian American/Asian Origin/Pacific Islander",
    "Latino-a/Hispanic",
    "American Indian/Alaska Native/Aboriginal Canadian",
    "European Origin/White",
    "Biracial/Multiracial",
    "Other",
];
pub const GENDERS: [&str; 4] = ["Male", "Female", "Transgender", "Other"];
pub const ORIENTATIONS: [&str; 5] = ["Heterosexual", "Gay", "Lesbian", "Bisexual", "Other"];

pub const CLIENT_AGES: [&str; 7] = [
    "0-2 years old", "3-5 years old", "6-12 years old", "13-17 years old",
    "18-64 years old", "65+ years old", "Unknown age",
];
pub const ADULT_AGES: [&str; 2] = ["18-64 years old", "65+ years old"];
pub const CHILD_AGES: [&str; 4] = ["0-2 years old", "3-5 years old", "6-12 years old", "13-17 years old"];

pub const DISABILITIES: [&str; 7] = [
    "Physical/Orthopedic Disability",
    "Blind/Visually Impaired",
    "Deaf/Hard of Hearing",
    "Learning/Cognitive Disability",
    "Developmental Disability",
    "Serious Mental Illness",
    "Other",
];

pub const GROUP_TYPES: [&str; 3] = ["Group Therapy", "Family Therapy", "Couples Therapy"];
pub const GROUP_AGES: [&str; 4] = ["18+ years old", "13-17 years old", "0-12 years old", "Unknown age"];

// Intervention
pub const INDIVIDUAL_THERAPY: &str = "Individual Therapy";
pub const CAREER_COUNSELING: &str = "Career Counseling";
pub const GROUP_COUNSELING: &str = "Group Counseling";
pub const FAMILY_THERAPY: &str = "Family Therapy";
pub const COUPLES_THERAPY: &str = "Couples Therapy";

pub const INTERVENTION_SECTIONS: [(&str, &[&str]); 7] = [
    ("Individual Therapy", &[INDIVIDUAL_THERAPY]),
    ("Career Counseling", &[CAREER_COUNSELING]),
    ("Group Counseling", &[GROUP_COUNSELING]),
    ("Family / Couples Therapy", &[FAMILY_THERAPY, COUPLES_THERAPY]),
    ("School Counseling", &[
        "School Counseling - Consultation",
        "School Counseling - Direct Intervention",
        "School Counseling - Other (specify)",
    ]),
    ("Other Psychological Interventions", &[
        "Telephone-Based Intervention Experience",
        "Sport Psychology/Performance Enhancement",
        "Medical/Health-Related Interventions",
        "Intake Interview/Structured Interview",
        "Substance Abuse Interventions",
        "Consultation (with the client or a parent, teacher, etc. of the client)",
        "Other Interventions (specify)",
    ]),
    ("Other Psychological Experience with Students and/or Organizations", &[
        "Supervision of Other Students Performing Intervention and Assessment Activities",
        "Program Development/Outreach Programming",
        "Outcome Assessment of Programs or Projects",
        "Systems Intervention/Organizational Consultation/Performance Improvement",
        "Other Psychological Experience with Students and/or Organizations (specify)",
    ]),
];

pub fn service_types() -> Vec<&'static str> {
    INTERVENTION_SECTIONS.iter().flat_map(|(_, s)| s.iter().copied()).collect()
}

/// Service types delivered to a client group of a given type.
pub const GROUP_SERVICE_TO_GROUP_TYPE: [(&str, &str); 3] = [
    (GROUP_COUNSELING, "Group Therapy"),
    (FAMILY_THERAPY, "Family Therapy"),
    (COUPLES_THERAPY, "Couples Therapy"),
];

/// The activity a group of this type logs ("Group Therapy" → "Group Counseling").
pub fn group_activity_for(group_type: &str) -> Option<&'static str> {
    GROUP_SERVICE_TO_GROUP_TYPE.iter().find(|(_, g)| *g == group_type).map(|(a, _)| *a)
}

pub fn group_type_for(activity: &str) -> Option<&'static str> {
    GROUP_SERVICE_TO_GROUP_TYPE.iter().find(|(a, _)| *a == activity).map(|(_, g)| *g)
}

/// Service types that don't need a client attached (organisational work).
pub fn no_client_ok(activity: &str) -> bool {
    INTERVENTION_SECTIONS[6].1.contains(&activity)
        || activity == "School Counseling - Consultation"
        || activity == "Consultation (with the client or a parent, teacher, etc. of the client)"
}

pub const CAREER_BUCKETS: [(&str, &[&str]); 3] = [
    ("Adults (18+)", &ADULT_AGES),
    ("Adolescents (13-17)", &["13-17 years old"]),
    ("Other / unknown age", &["0-2 years old", "3-5 years old", "6-12 years old", "Unknown age"]),
];

// Assessment
pub const ASSESSMENT_TYPES: [&str; 4] = ["Psychodiagnostic", "Neuropsychological", "Telephone-Based", "Other"];
pub const ASSESSMENT_PURPOSES: [&str; 2] = ["Clinical", "Research"];
pub const REPORT_TYPES: [&str; 2] = ["Standard Report", "Integrated Report"];
pub const INTEGRATED_REPORT: &str = "Integrated Report";

// Supervision
pub const SUPERVISION_TYPES: [&str; 2] = ["Individual Supervision", "Group Supervision"];
pub const SUPERVISOR_TYPES: [&str; 3] = [
    "Licensed Psychologist",
    "Allied Mental Health Professional (e.g., social workers, marriage and family therapists, psychiatrists)",
    "Other (e.g., advanced grad student supervised by licensed psychologist)",
];
pub fn supervisor_type_short(t: &str) -> &str {
    if t == SUPERVISOR_TYPES[0] { "Licensed Psychologist" }
    else if t == SUPERVISOR_TYPES[1] { "Allied Mental Health Professional" }
    else if t == SUPERVISOR_TYPES[2] { "Other" }
    else { t }
}

// Support
pub const SUPPORT_ACTIVITIES: [&str; 21] = [
    "Administration",
    "Assessment Report Writing",
    "Case Conferences",
    "Case Management",
    "Case Consultation",
    "Chart Review",
    "Clinical Writing/Progress Notes",
    "Coordinating Community Resources",
    "Grand Rounds",
    "Intervention Planning",
    "Observation",
    "Phone Support (including phone sessions prior to 3/2/20)",
    "Professional Consultation",
    "Professional Development",
    "Psychoeducational Group/Workshop",
    "Psychological Assessment Scoring/Interpretation",
    "Reading/Research/Preparation",
    "Seminars/Didactic Training",
    "Staff Meeting",
    "Video/Audio/Digital Recording Review",
    "Other",
];

// Cross-cutting
pub const MODALITIES: [&str; 3] = ["In person", "Telehealth (video)", "Telephone"];
pub const DEFAULT_MODALITY: &str = "In person";
pub const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn activities(category: HourCategory) -> Vec<&'static str> {
    match category {
        HourCategory::Intervention => service_types(),
        HourCategory::Assessment => ASSESSMENT_TYPES.to_vec(),
        HourCategory::Supervision => SUPERVISION_TYPES.to_vec(),
        HourCategory::Support => SUPPORT_ACTIVITIES.to_vec(),
    }
}

pub fn needs_specify(activity: &str) -> bool { activity.contains("(specify)") }

/// "Adults" / "Children/Adolescents" / None — for report & instrument tables.
pub fn age_band(age_group: Option<&str>) -> Option<&'static str> {
    let a = age_group?;
    if ADULT_AGES.contains(&a) { return Some("Adults"); }
    if CHILD_AGES.contains(&a) { return Some("Children/Adolescents"); }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HourCategory { Intervention, Assessment, Supervision, Support }

impl HourCategory {
    pub const ALL: [HourCategory; 4] =
        [HourCategory::Intervention, HourCategory::Assessment, HourCategory::Supervision, HourCategory::Support];
    pub fn raw(self) -> &'static str {
        match self {
            HourCategory::Intervention => "intervention",
            HourCategory::Assessment => "assessment",
            HourCategory::Supervision => "supervision",
            HourCategory::Support => "support",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            HourCategory::Intervention => "Intervention",
            HourCategory::Assessment => "Assessment",
            HourCategory::Supervision => "Supervision",
            HourCategory::Support => "Support",
        }
    }
    pub fn from_raw(s: &str) -> Option<HourCategory> {
        HourCategory::ALL.into_iter().find(|c| c.raw() == s)
    }
}

/// Everything the UI needs to build its pickers, in one JSON object.
pub fn as_json() -> serde_json::Value {
    serde_json::json!({
        "degrees": DEGREES, "settingTypes": SETTING_TYPES, "races": RACES, "genders": GENDERS,
        "orientations": ORIENTATIONS, "clientAges": CLIENT_AGES, "disabilities": DISABILITIES,
        "groupTypes": GROUP_TYPES, "groupAges": GROUP_AGES,
        "interventionSections": INTERVENTION_SECTIONS.iter().map(|(h, s)| serde_json::json!([h, s])).collect::<Vec<_>>(),
        "groupServiceToGroupType": GROUP_SERVICE_TO_GROUP_TYPE.iter().map(|(a, g)| (a.to_string(), serde_json::json!(g))).collect::<serde_json::Map<_, _>>(),
        "assessmentTypes": ASSESSMENT_TYPES, "assessmentPurposes": ASSESSMENT_PURPOSES,
        "reportTypes": REPORT_TYPES, "supervisionTypes": SUPERVISION_TYPES, "supervisorTypes": SUPERVISOR_TYPES,
        "supervisorTypeShort": SUPERVISOR_TYPES.iter().map(|t| (t.to_string(), serde_json::json!(supervisor_type_short(t)))).collect::<serde_json::Map<_, _>>(),
        "supportActivities": SUPPORT_ACTIVITIES, "modalities": MODALITIES, "weekdays": WEEKDAYS,
        "activities": {
            "intervention": activities(HourCategory::Intervention),
            "assessment": activities(HourCategory::Assessment),
            "supervision": activities(HourCategory::Supervision),
            "support": activities(HourCategory::Support),
        },
    })
}
