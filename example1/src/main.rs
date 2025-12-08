use std::{path::PathBuf, process::ExitCode};

use clap::Parser;
use pliron::linked_list::ContainsLinkedList;
use pliron::{
    arg_error_noloc, common_traits::Verify, context::Context, op::Op, operation::Operation,
    printable::Printable, result::Result, verify_error_noloc,
};
use pliron_llvm::{
    from_llvm_ir,
    llvm_sys::core::{
        llvm_get_first_basic_block, llvm_get_first_function, llvm_get_first_instruction,
        llvm_get_next_basic_block, llvm_get_next_function, llvm_get_next_instruction,
        llvm_is_declaration, LLVMContext, LLVMModule,
    },
    to_llvm_ir,
};
use std::ops::Deref;

#[derive(Parser)]
#[command(version, about="LLVM Optimizer", long_about = None)]
struct Cli {
    /// Input LLVM-IR (Assembly / Bitcode) file
    #[arg(short, value_name = "FILE")]
    input: PathBuf,

    /// Output LLVM file
    #[arg(short, value_name = "FILE")]
    output: PathBuf,

    /// Emit text assembly LLVM-IR
    #[arg(short = 'S', default_value_t = false)]
    text_output: bool,
}

fn run(cli: Cli, ctx: &mut Context) -> Result<()> {
    env_logger::init();

    let llvm_context = LLVMContext::default();
    let module = LLVMModule::from_ir_in_file(&llvm_context, cli.input.to_str().unwrap())
        .map_err(|err| arg_error_noloc!("{}", err))?;

    let pliron_module = from_llvm_ir::convert_module(ctx, &module)?;

    log::debug!("pliron LLVM-IR:\n{}", pliron_module.disp(ctx));

    pliron_module.get_operation().verify(ctx)?;

    let mut count = 0;

    let mut store_count = 0;

    let mut load_count = 0;

    count_all_instructions_pass_pliron(
        &pliron_module,
        ctx,
        &mut count,
        &mut load_count,
        &mut store_count,
    );

    log::info!("No of LLVM instructions in pliron module are {} \n", count);

    log::info!("No of Store Ops in pliron module are {} \n", store_count);

    log::info!("No of Load Ops in pliron module are {} \n", load_count);

    log::info!(
        "No of LLVM instructions in LLVMModule are {} \n",
        count_all_instructions_pass(module)
    );

    let module = to_llvm_ir::convert_module(ctx, &llvm_context, pliron_module)?;
    module
        .verify()
        .map_err(|err| verify_error_noloc!("{}", err.to_string()))?;

    if cli.text_output {
        module
            .asm_to_file(cli.output.to_str().unwrap())
            .map_err(|err| arg_error_noloc!("{}", err.to_string()))?;
    } else {
        module
            .bitcode_to_file(cli.output.to_str().unwrap())
            .map_err(|_err| arg_error_noloc!("{}", "Error writing bitcode to file"))?;
    }
    Ok(())
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let ctx = &mut Context::default();
    pliron::builtin::register(ctx);
    pliron_llvm::register(ctx);

    match run(cli, ctx) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{}", e.disp(ctx));
            ExitCode::FAILURE
        }
    }
}

fn count_all_instructions_pass_pliron(
    pliron_op: &dyn Op,
    ctx: &Context,
    count: &mut i32,
    load_count: &mut i32,
    store_count: &mut i32,
) {
    for regions in pliron_op.get_operation().deref(ctx).regions() {
        for blocks in regions.deref(ctx).iter(ctx) {
            for oper in blocks.deref(ctx).iter(ctx) {
                (*count) += 1;
                let op = Operation::get_op(oper, ctx);
                let op_id = op.get_opid();
                let op_name = op_id.name.deref();
                //log::debug!("{}\n", op_name);
                if *op_name == String::from("load") {
                    (*load_count) += 1;
                } else if *op_name == String::from("store") {
                    (*store_count) += 1;
                }
                count_all_instructions_pass_pliron(&(*op), ctx, count, load_count, store_count);
            }
        }
    }
}

fn count_all_instructions_pass(module: LLVMModule) -> usize {
    let mut total = 0usize;

    let mut func = llvm_get_first_function(&module);

    while let Some(func_value) = func {
        //log::debug!("some func value");
        // Skip pure declarations (no body)
        if !llvm_is_declaration(func_value) {
            let mut bb = llvm_get_first_basic_block(func_value);
            while let Some(bb_value) = bb {
                let mut inst = llvm_get_first_instruction(bb_value);
                while let Some(inst_value) = inst {
                    total += 1;
                    inst = llvm_get_next_instruction(inst_value);
                }
                bb = llvm_get_next_basic_block(bb_value);
            }
        }
        func = llvm_get_next_function(func_value);
    }

    total
}
