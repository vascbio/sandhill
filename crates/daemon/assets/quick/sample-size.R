# Prospective planning. Keep the numerical core self-contained for export.
sandhill_size_core <- function(d, s, paired, alpha, target, fixed, only_power=FALSE) {
  # Condition on the ratio of the independent sample variances. Their
  # sum is independent of this beta variate (animal-numbers-plan §5).
  power_at <- function(n, delta=d) {
    v <- n-1
    if (delta/s*sqrt(n/2)>50) return(1)
    if (paired) return(power.t.test(n=n,delta=delta,sd=s,type="paired",
                                  sig.level=alpha,strict=TRUE)$power)
    k <- delta/s*sqrt(n/2)
    integrate(function(u) {
      b <- qbeta(u,v/2,v/2)
      q <- qt(1-alpha/2,v/(b^2+(1-b)^2))
      pt(-q,2*v,k)+pt(q,2*v,k,lower.tail=FALSE)
    },0,1,rel.tol=1e-8)$value
  }
  if(only_power) return(power_at(fixed))
  lo <- 1
  hi <- 2
  while (power_at(hi)<target) {
    lo <- hi
    hi <- min(100000,2*hi)
    if (lo==hi) stop("More than 100,000 units per group. Check the difference and SD.")
  }
  while (hi-lo>1) {
    mid <- floor((lo+hi)/2)
    if (power_at(mid)>=target) hi <- mid else lo <- mid
  }
  upper <- s/sqrt(fixed)
  while(power_at(fixed,upper)<target) upper <- upper*2
  mde <- uniroot(function(x) power_at(fixed,x*s)-target,c(0,upper/s),tol=1e-8)$root*s
  grid <- unique(sort(c(round(seq(2,max(hi,fixed)*1.25,length.out=24)),hi,fixed)))
  list(n=hi,power=power_at(hi),fixed_power=power_at(fixed),mde=mde,
       curve=lapply(grid,function(n) list(n=n,p=power_at(n))))
}

size_sd <- function(sem,n) as.numeric(sem)*sqrt(as.numeric(n))
size_prepare <- function(n,loss) ceiling(signif(n/(1-loss),14))

size_number <- function(x, name, limit=Inf, zero=FALSE) {
  y <- suppressWarnings(as.numeric(x))
  if (length(y)!=1 || !is.finite(y) || y<0 || (!zero && y==0) || y>=limit)
    stop(paste("Check",name))
  y
}

sandhill_size <- function(a) {
  if (identical(a$design,"batch") && isTRUE(a$count %in% 2:4) && any(vapply(a[paste0("attached",seq_len(as.integer(a$count)))],is.list,FALSE))) return(assay_batch(a))
  if (isTRUE(a$design %in% c("qpcr","blot"))) return(size_assay(a))
  if (isTRUE(a$design %in% c("visits","batch"))) return(size_visits(a))
  if (a$design %in% c("binary","time")) return(size_events(a))
  if (identical(a$purpose,"next") && a$unit %in% c("animal","cage","litter") && a$design %in% c("groups","factor")) return(size_groups(a))
  if (!identical(a$purpose,"next"))
    stop("Plan a new study with a meaningful difference chosen in advance. For completed work, report the difference and its confidence interval.")
  if (!identical(a$unit,"animal")) stop("Count independent animals, not sections, wells or repeated readings.")
  number <- size_number
  count <- function(x) {
    n <- number(x,"the number of independent units",100001)
    if (n<2 || n!=floor(n)) stop("Use a whole number from 2 to 100,000.")
    n
  }
  if (length(a$design)!=1 || !a$design %in% c("independent","pairs","before")) stop("Choose how the animals are matched.")
  paired <- a$design!="independent"
  if (!nzchar(trimws(a$source)) || !nzchar(trimws(a$outcome))) stop("Name the measurement and where the spread came from.")
  alpha <- number(a$alpha,"the false positive rate",50)/100
  target <- number(a$power,"power",100)/100
  if (alpha<.0001 || target<=.5) stop("Use an error rate of at least 0.01% and power above 50%.")
  loss <- number(a$loss,"expected loss",100,zero=TRUE)/100
  d <- number(a$delta,"the meaningful difference")
  fixed <- count(a$fixed)
  n0 <- if (length(a$pilot_n) && nzchar(a$pilot_n)) count(a$pilot_n) else NULL
  df <- n0-1
  if (length(a$spread)!=1) stop("Choose a source of variation.")
  if (a$spread=="table") {
    # Paste a rectangular selection from Measurements, one row per unit.
    rows <- strsplit(trimws(a$pilot),"[,;\n]")[[1]]
    cells <- strsplit(trimws(rows),"[[:space:]]+")
    if (length(rows)<2 || any(lengths(cells)!=3)) stop("Paste ID and two values per row. Separate rows with a comma.")
    m <- do.call(rbind,cells)
    if (anyDuplicated(m[,1])) stop("Repeated ID. Average sections or wells within each animal first.")
    x <- as.numeric(m[,2]); y <- as.numeric(m[,3])
    n0 <- nrow(m)
    df <- (n0-1)*if (paired) 1 else 2
    s <- if (paired) sd(x-y) else sqrt((var(x)+var(y))/2)
  } else if (a$spread=="range") {
    parts <- strsplit(a$sd,",",fixed=TRUE)[[1]]
    if (length(parts)<2 || length(parts)>5) stop("Give two to five SDs separated by commas.")
    s <- sort(vapply(parts,number,0,name="each SD",USE.NAMES=FALSE))
  } else {
    if (!a$spread %in% c("sd","sem")) stop("Confirm whether the paper reports SD or SEM.")
    s <- number(a$sd,"SD or SEM")
    if (a$spread=="sem") s <- size_sd(s,count(a$pilot_n))
  }
  if (any(!is.finite(s) | s<=0)) stop("Use a positive SD from independent measurements.")
  if (any(d/s<1e-6 | d/s>100)) stop("Check the units of the difference and SD.")
  ans <- lapply(s,function(v) sandhill_size_core(d,v,paired,alpha,target,fixed))
  z <- ans[[length(ans)]]
  z$range <- paste(sprintf("%g → %d",s,vapply(ans,function(x)x$n,0)),collapse=", ")
  z$sd <- max(s)
  z$small <- length(n0)>0 && n0<10
  z$pilot <- if (length(n0)) sprintf("Pilot n = %d. One-sided 95%% upper SD under normal sampling: %.3g.",n0,z$sd*sqrt(df/qchisq(.05,df))) else ""
  z$prepare <- size_prepare(z$n,loss)
  z$total <- z$prepare*if(a$design=="before") 1 else 2
  z$enough <- pbinom(z$n-1,z$prepare,1-loss,lower.tail=FALSE)^if(paired) 1 else 2
  unit <- if (paired) "complete pairs" else "animals per group"
  test <- if (paired) "paired t-test" else "Welch t-test"
  z$methods <- sprintf(paste("For %s we planned a two-sided %s (alpha %g) to detect a difference of %g.",
    "Assuming normal sampling and %s SD %g (%s), %d %s give %.1f%% power (target %.1f%%).",
    "Allowing %.1f%% loss of %s on average, we plan %d %s, %d animals in total.",
    "Power is conditional on evaluable numbers. See ARRIVE 2.0 item 2 and NC3Rs EDA, Group and sample size."),
    a$outcome,test,alpha,d,if(paired)"a within-pair difference" else "a common within-group",z$sd,a$source,
    z$n,unit,100*z$power,100*target,100*loss,unit,z$prepare,unit,z$total)
  z$code <- paste0("local({\ncalculate <- ",paste(deparse(sandhill_size_core),collapse="\n"),
    "\nz <- calculate(",paste(c(d,z$sd,paired,alpha,target,fixed),collapse=","),")",
    "\nz$prepare <- ceiling(signif(z$n / (1 - ",loss,"),14))\nz$total <- z$prepare * ",if(a$design=="before")1 else 2,"\nz\n})")
  list(sentence=sprintf("%d %s to analyse. Prepare %d animals.",z$n,unit,z$total),facts=z)
}
