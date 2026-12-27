use super::*;

#[test]
fn between_japanese_and_english_itself_other_languages_with_firefox() {
    assert_eq!(Some(vec![Step::new(true, "ja", "en")]), steps("ja", "en"));
    assert_eq!(Some(vec![Step::new(true, "en", "ja")]), steps("en", "ja"));
    assert_eq!(
        Some(vec![Step::new(true, "ja", "en"), Step::new(false, "en", "de")]),
        steps("ja", "de")
    );
    // The Translate page, into Japanese
    assert_eq!(
        Some(vec![Step::new(false, "fr", "en"), Step::new(true, "en", "ja")]),
        steps("fr", "ja")
    );
    assert_eq!(None, steps("fr", "de"));
    assert_eq!(None, steps("ja", "ja"));
}

#[test]
fn told_which_way_and_answered_without_subtitle_dashes() {
    assert_eq!("Translate to English.", system_prompt("en"));
    assert_eq!("Translate to Japanese.", system_prompt("ja"));
    assert_eq!("You got a big chest.", clean("- You got a big chest.\n"));
    assert_eq!("I'm fine - really.", clean("I'm fine - really."));
}

#[test]
fn a_thread_for_each_fast_core() {
    // Snapdragon 8 Gen 2: 3 × A510, 2 × A710, 2 × A715, X3
    let gen2_capacity = [325, 325, 325, 825, 825, 825, 825, 1024];
    let gen2_khz = [
        2_016_000, 2_016_000, 2_016_000, 2_803_200, 2_803_200, 2_803_200, 2_803_200, 3_187_200,
    ];
    assert_eq!(4, threads(&gen2_capacity, &gen2_khz, 8));
    assert_eq!(4, threads(&[], &gen2_khz, 8));
    // Tensor G3: 4 × A510, 4 × A715 at 81% of the X3's clock rate, X3
    let g3_capacity = [250, 250, 250, 250, 620, 620, 620, 620, 1024];
    let g3_khz = [
        1_704_000, 1_704_000, 1_704_000, 1_704_000, 2_367_000, 2_367_000, 2_367_000, 2_367_000, 2_910_000,
    ];
    assert_eq!(4, threads(&g3_capacity, &g3_khz, 9));
    assert_eq!(4, threads(&[], &g3_khz, 9));
    // Six A55s at 83% of two A78s' clock rate: only their capacity tells them apart
    let mid_capacity = [410, 410, 410, 410, 410, 410, 1024, 1024];
    let mid_khz = [
        2_000_000, 2_000_000, 2_000_000, 2_000_000, 2_000_000, 2_000_000, 2_400_000, 2_400_000,
    ];
    assert_eq!(2, threads(&mid_capacity, &mid_khz, 8));
    assert_eq!(4, threads(&[], &mid_khz, 8));
    // Intel's performance and efficient cores, the same capacity for all: by the clock rate
    let intel_khz = [
        4_900_000, 4_900_000, 4_900_000, 4_900_000, 3_600_000, 3_600_000, 3_600_000, 3_600_000,
    ];
    assert_eq!(4, threads(&[1024; 8], &intel_khz, 8));
    assert_eq!(
        2,
        threads(&[], &[4_400_000, 4_400_000, 3_300_000, 3_300_000, 3_300_000, 3_300_000], 6)
    );
    // A computer's cores a little apart (AMD's preferred cores): all of them, up to 4
    assert_eq!(
        4,
        threads(&[], &[5_100_000, 5_150_000, 5_200_000, 5_050_000, 5_100_000, 5_100_000], 6)
    );
    assert_eq!(2, threads(&[1024, 1024], &[3_400_000, 3_500_000], 2));
    // Nothing known: the cores, as before
    assert_eq!(4, threads(&[], &[], 8));
    assert_eq!(3, threads(&[], &[], 3));
    assert_eq!(1, threads(&[], &[], 0));
}
