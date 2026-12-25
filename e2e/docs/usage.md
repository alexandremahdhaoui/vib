# End to end cases of vib

`cases.yaml` declares the end to end cases of vib. The generator `vectors-rust`
turns the cases into the program `zz_generated_cases.rs`. The stage `e2e` runs
this program inside bubblewrap, so no case reaches the files of the user.
